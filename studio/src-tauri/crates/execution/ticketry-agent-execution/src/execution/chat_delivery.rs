//! Delivering one ticket stage run to the chat host (D-11).
//!
//! The destination is admitted, prepared and leased before any incumbent is
//! touched, so a host that cannot take it, or material it cannot run, leaves
//! the current agents live (D-10). A replacing decision ends prior Workflow
//! runs and confirms cleanup. The decision is spent, the lease renewed and the
//! first prompt sent. Every outcome marks the decision delivered exactly
//! once (D-29): a refusal, an incumbent that would not end, or a start.
//! One refusal is waited out instead: an automated decision (auto-start or
//! retry) meeting a host that is installed but still starting stays pending
//! for the next reconciliation pass, for at most [`STARTUP_GRACE`] after the
//! host was installed (D-34). A handoff edge with a live chat incumbent never
//! reaches here: launch delivery continues that run as a follow-up (S4).
//! Launch delivery is the only caller; a Graph Run child prepares its chat
//! launch itself.

use std::time::Duration;

use sea_orm::DatabaseConnection;

use ticketry_launch::{CreateTerminalSession, TerminalLaunchError, TerminalLaunchErrorCode};
use ticketry_runs::{
    end_chat_run, AttemptOutcome, DeliveryMode, EndOfLifeOrigin, LaunchPreparationParticipant,
    RunsServices,
};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{mark_delivered, CallerScope, LaunchPolicyDecision};

use super::launch_delivery::{acts_on_workflow_chat, record_delivery_mode};
use super::launch_delivery_failure::DeliveryFailure;
use super::launched_run::LaunchedRun;
use super::replacement::{failure_message, settle_replacement_failure};
use super::run_ending::end_live_runs;

/// One chat delivery's inputs besides the decision: the request launch
/// delivery built (worktree identity, composed prompt), the attempt it
/// settles, and a caller's claim that joins the preparation transaction.
pub(crate) struct ChatLaunch<'a> {
    pub request: CreateTerminalSession,
    pub automation_attempt_id: Option<&'a str>,
    pub claim: Option<&'a dyn LaunchPreparationParticipant>,
}

/// How long after the chat host is installed an automated delivery waits
/// for it to start taking ticket launches before a refusal is spent.
const STARTUP_GRACE: Duration = Duration::from_secs(120);

pub(super) async fn deliver(
    service: &TerminalLaunchService,
    database: &DatabaseConnection,
    cleanup: &TerminalCleanupService,
    decision: &LaunchPolicyDecision,
    launch: ChatLaunch<'_>,
) -> Result<LaunchedRun, DeliveryFailure> {
    let ChatLaunch {
        request,
        automation_attempt_id,
        claim,
    } = launch;
    let retryable_scope = decision.caller_scope != CallerScope::Retry;
    let prepared = match service.prepare_chat_ticket(request, decision, claim).await {
        Ok(prepared) => prepared,
        Err(error) if waits_for_startup(service, decision, &error) => {
            // Nothing written, nothing spent: the next pass delivers it.
            return Err(error.into());
        }
        Err(error) if is_refusal(&error) => {
            // Nothing was written and no incumbent was touched: the decision
            // is spent and the attempt says why, so no replay retries it.
            mark_delivered(database, &decision.decision_id)
                .await
                .map_err(|error| error.code().to_owned())?;
            let retryable = retryable_scope && refusal_is_retryable(&error);
            settle_refusal(database, automation_attempt_id, &error, retryable).await?;
            return Err(error.into());
        }
        Err(error) => return Err(error.into()),
    };
    // The lease must outlast ending the incumbents (an idle wait each).
    service.renew_chat_ticket(&prepared).await?;
    let ending = if acts_on_workflow_chat(decision) {
        end_live_runs(
            database,
            cleanup,
            service.chat_host(),
            &decision.task_id,
            &prepared.agent_run_id,
        )
        .await
    } else {
        Ok(())
    };
    if let Err(error) = ending {
        // Settle the destination under our own lease before anything is
        // sent, so recovery never starts a launch whose replacement failed.
        end_chat_run(
            database,
            &prepared.agent_run_id,
            EndOfLifeOrigin::WorkflowDecision,
            Some(&prepared.start.lease_owner),
        )
        .await
        .map_err(|error| error.to_string())?;
        mark_delivered(database, &decision.decision_id)
            .await
            .map_err(|error| error.code().to_owned())?;
        settle_replacement_failure(database, automation_attempt_id, &error, retryable_scope)
            .await?;
        eprintln!(
            "Ticketry chat delivery {}: {}: {}",
            decision.decision_id,
            error.detail(),
            failure_message(&error)
        );
        return Err(error.code().to_owned().into());
    }
    mark_delivered(database, &decision.decision_id)
        .await
        .map_err(|error| error.code().to_owned())?;
    // A lost lease means another executor (recovery) owns the effect now.
    service.renew_chat_ticket(&prepared).await?;
    let launched = service.start_chat_ticket(prepared).await?;
    record_delivery_mode(database, automation_attempt_id, DeliveryMode::StartedFresh).await?;
    Ok(LaunchedRun::from(launched))
}

/// Refusals that come before anything is written: the host cannot take a
/// ticket now, the material is one the chat host cannot run, or the task's
/// folder is missing or not a Git checkout on a branch (D-33).
fn is_refusal(error: &TerminalLaunchError) -> bool {
    matches!(
        error.code,
        TerminalLaunchErrorCode::ChatHostUnavailable
            | TerminalLaunchErrorCode::ChatProviderUnsupported
            | TerminalLaunchErrorCode::ChatProfileUnsupported
            | TerminalLaunchErrorCode::UnusableFolder
            | TerminalLaunchErrorCode::ChatFolderNotACheckout
    )
}

/// Only a host that is down can take the same launch later. Material the
/// chat host cannot run, and a folder with no usable checkout, never become
/// runnable by retrying the same launch: the person must change something
/// first, so no Retry is offered.
fn refusal_is_retryable(error: &TerminalLaunchError) -> bool {
    error.code == TerminalLaunchErrorCode::ChatHostUnavailable
}

/// An automated decision refused only because the installed host is still
/// starting: left pending rather than spent, within the startup grace.
fn waits_for_startup(
    service: &TerminalLaunchService,
    decision: &LaunchPolicyDecision,
    error: &TerminalLaunchError,
) -> bool {
    error.code == TerminalLaunchErrorCode::ChatHostUnavailable
        && matches!(
            decision.caller_scope,
            CallerScope::AutoStart | CallerScope::Retry
        )
        && service.chat_host().is_starting(STARTUP_GRACE)
}

async fn settle_refusal(
    database: &DatabaseConnection,
    automation_attempt_id: Option<&str>,
    error: &TerminalLaunchError,
    retryable: bool,
) -> Result<(), String> {
    let Some(attempt_id) = automation_attempt_id else {
        return Ok(());
    };
    RunsServices::new(database.clone())
        .attempts()
        .record_outcome(
            attempt_id,
            AttemptOutcome::Failed {
                error: error.to_string(),
                failure: serde_json::json!({
                    "code": error.code_str(),
                    "detail": error.to_string(),
                }),
                retryable,
            },
        )
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_admission_and_host_refusals_spend_the_decision_before_preparing() {
        for (code, refusal) in [
            (TerminalLaunchErrorCode::ChatHostUnavailable, true),
            (TerminalLaunchErrorCode::ChatProviderUnsupported, true),
            (TerminalLaunchErrorCode::ChatProfileUnsupported, true),
            (TerminalLaunchErrorCode::EffectBusy, false),
            (TerminalLaunchErrorCode::Storage, false),
            (TerminalLaunchErrorCode::UnusableFolder, true),
            (TerminalLaunchErrorCode::ChatFolderNotACheckout, true),
            (TerminalLaunchErrorCode::Conflict, false),
        ] {
            assert_eq!(
                is_refusal(&TerminalLaunchError::new(code, "x")),
                refusal,
                "{code:?}"
            );
        }
    }

    #[test]
    fn only_a_host_that_is_down_is_a_retryable_refusal() {
        for (code, retryable) in [
            (TerminalLaunchErrorCode::ChatHostUnavailable, true),
            (TerminalLaunchErrorCode::ChatProviderUnsupported, false),
            (TerminalLaunchErrorCode::ChatProfileUnsupported, false),
            (TerminalLaunchErrorCode::UnusableFolder, false),
            (TerminalLaunchErrorCode::ChatFolderNotACheckout, false),
        ] {
            assert_eq!(
                refusal_is_retryable(&TerminalLaunchError::new(code, "x")),
                retryable,
                "{code:?}"
            );
        }
    }
}

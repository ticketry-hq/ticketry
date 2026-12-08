//! Ending a work item's previous agents before a replacement launch.
//!
//! A fresh launch must own the work item alone: every still-live run, on the
//! terminal or the chat host, is ended and confirmed before the destination
//! spawns (see `run_ending`), and a failure to end one settles the launching
//! Automation Attempt so it cannot wait forever. A chat run whose host could
//! not confirm its work stopped settles `previous_run_unconfirmed`; a live
//! chat run with no chat host installed settles `chat_host_unavailable`; a
//! terminal failure keeps `previous_agent_not_ended`. The destination's
//! prepared Launch Effect is settled failed with it, so recovery never starts
//! a launch whose replacement failed.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use ticketry_entities::launch_effect;
use ticketry_launch::ChatHostSlot;
use ticketry_runs::{AttemptOutcome, LaunchOutcome, RunsPersistenceErrorCode, RunsServices};
use ticketry_terminal::TerminalCleanupService;
use ticketry_work_management::{mark_delivered, CallerScope, LaunchPolicyDecision};

use super::run_ending::{end_live_runs, RunEndingError};

/// End every live run the work item still owns, then either return so the
/// replacement can launch or spend the decision and settle the attempt with
/// the failure. A destination that cannot launch leaves the current agent
/// alone, and execute_accepted must not spawn until the end is confirmed.
pub(super) async fn end_live_agents(
    database: &DatabaseConnection,
    cleanup: &TerminalCleanupService,
    chat: &ChatHostSlot,
    decision: &LaunchPolicyDecision,
    automation_attempt_id: Option<&str>,
    destination_run_id: &str,
) -> Result<(), String> {
    // A reconciler may have read this decision before another caller
    // delivered it. Its destination is the same launch, never a previous
    // agent to replace.
    let ended = end_live_runs(
        database,
        cleanup,
        chat,
        &decision.task_id,
        Some(destination_run_id),
    )
    .await;
    if let Err(error) = ended {
        let retryable = decision.caller_scope != CallerScope::Retry;
        // The effect first: while the decision is undelivered, terminal
        // recovery leaves it alone; once delivered, only its settled state
        // keeps recovery from starting it.
        settle_destination(database, destination_run_id, &error, retryable).await?;
        mark_delivered(database, &decision.decision_id)
            .await
            .map_err(|error| error.code().to_owned())?;
        settle_replacement_failure(database, automation_attempt_id, &error, retryable).await?;
        return Err(error.code().to_owned());
    }
    Ok(())
}

/// Lease time for settling a destination nobody may start.
const SETTLE_LEASE_SECONDS: i64 = 60;

/// Settles the destination's still-prepared Launch Effect failed with the
/// replacement's code, cleanup confirmed: nothing was started. An effect
/// another executor holds, or one already settled, is left to its owner.
async fn settle_destination(
    database: &DatabaseConnection,
    destination_run_id: &str,
    error: &RunEndingError,
    retryable: bool,
) -> Result<(), String> {
    let effects = launch_effect::Entity::find()
        .filter(launch_effect::Column::AgentRunId.eq(destination_run_id))
        .filter(launch_effect::Column::State.is_in(["prepared", "leased"]))
        .all(database)
        .await
        .map_err(|error| error.to_string())?;
    let runs = RunsServices::new(database.clone());
    let owner = format!("replacement-failed:{destination_run_id}");
    for effect in effects {
        match runs
            .effects()
            .claim(&effect.effect_id, &owner, SETTLE_LEASE_SECONDS)
            .await
        {
            Ok(_) => {}
            Err(error) if error.code() == RunsPersistenceErrorCode::LaunchConflict => continue,
            Err(error) => return Err(error.to_string()),
        }
        runs.effects()
            .record_outcome(
                &effect.effect_id,
                &owner,
                LaunchOutcome::Failed {
                    code: error.code().to_owned(),
                    message: failure_message(error).to_owned(),
                    retryable,
                    cleanup_confirmed: true,
                },
            )
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(super) fn failure_message(error: &RunEndingError) -> &'static str {
    match error {
        RunEndingError::Unconfirmed { .. } => "The previous chat agent was not confirmed stopped.",
        RunEndingError::NoChatHost { .. } => {
            "The previous chat agent is still live and no chat host is running to stop it. \
             End it, then try again."
        }
        RunEndingError::Failed { .. } => "The previous agent could not be ended.",
    }
}

pub(super) async fn settle_replacement_failure(
    database: &DatabaseConnection,
    automation_attempt_id: Option<&str>,
    error: &RunEndingError,
    retryable: bool,
) -> Result<(), String> {
    let Some(attempt_id) = automation_attempt_id else {
        return Ok(());
    };
    let message = failure_message(error);
    RunsServices::new(database.clone())
        .attempts()
        .record_outcome(
            attempt_id,
            AttemptOutcome::Failed {
                error: message.to_owned(),
                failure: serde_json::json!({
                    "code": error.code(),
                    "detail": error.detail(),
                }),
                retryable,
            },
        )
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}

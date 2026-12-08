//! Ending a work item's previous agents before a replacement launch.
//!
//! A fresh launch must own the work item alone: every still-live run, on the
//! terminal or the chat host, is ended and confirmed before the destination
//! spawns (see `run_ending`), and a failure to end one settles the launching
//! Automation Attempt so it cannot wait forever. A chat run whose host could
//! not confirm its work stopped settles `previous_run_unconfirmed`; a terminal
//! failure keeps `previous_agent_not_ended`.

use sea_orm::DatabaseConnection;

use ticketry_launch::ChatHostSlot;
use ticketry_runs::{AttemptOutcome, RunsServices};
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
        mark_delivered(database, &decision.decision_id)
            .await
            .map_err(|error| error.code().to_owned())?;
        settle_replacement_failure(
            database,
            automation_attempt_id,
            &error,
            decision.caller_scope != CallerScope::Retry,
        )
        .await?;
        return Err(error.code().to_owned());
    }
    Ok(())
}

async fn settle_replacement_failure(
    database: &DatabaseConnection,
    automation_attempt_id: Option<&str>,
    error: &RunEndingError,
    retryable: bool,
) -> Result<(), String> {
    let Some(attempt_id) = automation_attempt_id else {
        return Ok(());
    };
    let message = match error {
        RunEndingError::Unconfirmed { .. } => "The previous chat agent was not confirmed stopped.",
        RunEndingError::Failed { .. } => "The previous agent could not be ended.",
    };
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

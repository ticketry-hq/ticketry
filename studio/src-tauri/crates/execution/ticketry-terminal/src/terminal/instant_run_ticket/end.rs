//! The `end` patch of `update_agent_run`: Ticketry ends a chat run.
//!
//! One transaction records the Terminated fact (a person's stop) and the
//! chat cleanup journal row, so the end stands even while the chat host is
//! down. No T3 call is made here: the chat host drains the journal and stops
//! the T3 turn when it is Ready. A terminal run ends through
//! `terminal_session_update`, the existing seam.

use sea_orm::{DatabaseConnection, EntityTrait, TransactionTrait};
use seaography::async_graphql::Result;
use ticketry_entities::agent_run;
use ticketry_runs::{
    record_chat_cleanup_in, EndOfLifeOrigin, RunsServices, TerminalFact, TerminalOutcome,
};

use super::update::{chat_run, typed};

pub(super) async fn end_chat_run(
    database: &DatabaseConnection,
    id: &str,
) -> Result<agent_run::Model> {
    let run = chat_run(
        database,
        id,
        "agent_run_end_unsupported",
        "This run lives in a terminal; use terminal_session_update to end it.",
    )
    .await?;
    if run.ended_at.is_some() {
        return Ok(run);
    }
    let runs = RunsServices::new(database.clone());
    let transaction = database.begin().await.map_err(write_failed)?;
    let acceptance = runs
        .lifecycle()
        .apply_terminal_fact_in_attributed(
            &transaction,
            TerminalFact {
                agent_run_id: id.to_owned(),
                outcome: TerminalOutcome::Terminated,
                occurred_at: chrono::Utc::now().to_rfc3339(),
                exit_code: None,
            },
            EndOfLifeOrigin::PersonStopAction,
        )
        .await
        .map_err(write_failed)?;
    record_chat_cleanup_in(&transaction, id)
        .await
        .map_err(write_failed)?;
    transaction.commit().await.map_err(write_failed)?;
    if acceptance.applied {
        runs.lifecycle().events().wake_committed();
    }
    agent_run::Entity::find_by_id(id)
        .one(database)
        .await
        .map_err(write_failed)?
        .ok_or_else(|| typed("agent_run_not_found", "This run no longer exists."))
}

fn write_failed(error: impl std::fmt::Display) -> seaography::async_graphql::Error {
    eprintln!("[agent-run] end failed: {error}");
    typed("agent_run_end_failed", "The run could not be ended.")
}

#[cfg(test)]
#[path = "end_tests.rs"]
mod tests;

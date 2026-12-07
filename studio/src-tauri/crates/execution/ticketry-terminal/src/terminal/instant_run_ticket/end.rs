//! The `end` patch of `update_agent_run`: Ticketry ends a chat run.
//!
//! `ticketry_runs::end_chat_run` records the Terminated fact (a person's
//! stop), the chat cleanup journal row and the settlement of any launch still
//! in flight in one transaction, so the end stands even while the chat host
//! is down. No T3 call is made here: the chat host drains the journal and
//! stops the T3 turn when it is Ready. A terminal run ends through
//! `terminal_session_update`, the existing seam.

use sea_orm::{DatabaseConnection, EntityTrait};
use seaography::async_graphql::Result;
use ticketry_entities::agent_run;
use ticketry_runs::EndOfLifeOrigin;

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
    ticketry_runs::end_chat_run(database, id, EndOfLifeOrigin::PersonStopAction, None)
        .await
        .map_err(write_failed)?;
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

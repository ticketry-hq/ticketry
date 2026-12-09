//! The `close` patch of `update_agent_run`: a person closes a chat tab.
//!
//! Closing is ending plus putting away. `ticketry_runs::close_chat_run` ends a
//! live run exactly as the `end` patch does (a person's stop, the chat cleanup
//! journal row and the settlement of any launch still in flight) and sets
//! `closed_at`, in one transaction. An ended run only gains `closed_at`; a
//! closed run is returned unchanged. No T3 call is made, so the close stands
//! while the chat host is down. A terminal run closes through
//! `terminal_session_update` and is refused here with End's code.

use sea_orm::{DatabaseConnection, EntityTrait};
use seaography::async_graphql::Result;
use ticketry_entities::agent_run;

use super::update::{chat_run, typed};

pub(super) async fn close_chat_run(
    database: &DatabaseConnection,
    id: &str,
) -> Result<agent_run::Model> {
    let run = chat_run(
        database,
        id,
        "agent_run_end_unsupported",
        "This run lives in a terminal; use terminal_session_update to close it.",
    )
    .await?;
    if run.closed_at.is_some() {
        return Ok(run);
    }
    ticketry_runs::close_chat_run(database, id)
        .await
        .map_err(write_failed)?;
    agent_run::Entity::find_by_id(id)
        .one(database)
        .await
        .map_err(write_failed)?
        .ok_or_else(|| typed("agent_run_not_found", "This run no longer exists."))
}

/// The page shows this after "Chat could not be closed: ", so it gives the
/// reason and the next step rather than repeating the failure.
fn write_failed(error: impl std::fmt::Display) -> seaography::async_graphql::Error {
    eprintln!("[agent-run] close failed: {error}");
    typed(
        "agent_run_close_failed",
        "Ticketry could not save the close. Try again.",
    )
}

#[cfg(test)]
#[path = "close_tests.rs"]
mod tests;

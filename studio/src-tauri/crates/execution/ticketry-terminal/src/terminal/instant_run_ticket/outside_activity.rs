//! The `acknowledgeOutsideActivity` patch of `update_agent_run`: the person
//! has seen what happened in T3 after the chat ended.
//!
//! Clears only `t3_outside_activity_at`; the watcher's cursor stays, so the
//! same T3 turn never marks the chat again. The column is never otherwise
//! caller-writable.

use sea_orm::{ActiveModelTrait, DatabaseConnection, IntoActiveModel, Set};
use seaography::async_graphql::Result;
use ticketry_entities::agent_run;

use super::update::{chat_run, typed};

pub(super) async fn acknowledge_outside_activity(
    database: &DatabaseConnection,
    id: &str,
) -> Result<agent_run::Model> {
    let run = chat_run(
        database,
        id,
        "agent_run_outside_activity_unsupported",
        "Only a chat run has activity outside Ticketry.",
    )
    .await?;
    if run.t3_outside_activity_at.is_none() {
        return Ok(run);
    }
    let mut patch = run.into_active_model();
    patch.t3_outside_activity_at = Set(None);
    patch.update(database).await.map_err(|_| {
        typed(
            "agent_run_outside_activity_write_failed",
            "The activity could not be marked as seen.",
        )
    })
}

#[cfg(test)]
#[path = "outside_activity_tests.rs"]
mod tests;

//! A keyed follow-up's journal state, read without a chat host.
//!
//! A chat handoff journals one `t3_thread_commands` row per delivery key
//! before it sends anything. Whether such a row exists decides whether a
//! handoff that cannot reach the chat host now may spend its decision: a row
//! means something may already have gone out, so the handoff waits for
//! recovery to settle it instead (D-29).

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

use super::error::RunsPersistenceError;

/// The state (`pending`, `accepted` or `rejected`) of the follow-up `key`
/// journaled for `agent_run_id`; `None` when nothing was journaled for it,
/// or the chat journal is not installed.
pub async fn keyed_dispatch_state(
    database: &DatabaseConnection,
    agent_run_id: &str,
    key: &str,
) -> Result<Option<String>, RunsPersistenceError> {
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 't3_thread_commands'",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(None);
    }
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT state FROM t3_thread_commands WHERE agent_run_id = ? AND delivery_key = ?",
            [agent_run_id.into(), key.into()],
        ))
        .await?;
    Ok(match row {
        Some(row) => Some(row.try_get::<String>("", "state")?),
        None => None,
    })
}

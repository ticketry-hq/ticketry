//! The work that keeps the chat server from being changed (plan D17): runs
//! and their cleanups belong to the server they started on.
//!
//! For one environment, *work that blocks* is a chat run not ended (a launch
//! still prepared or leased included) whose environment is that one or not
//! yet known, and, only while the host is Ready, a cleanup not yet confirmed
//! for such a run. Rows of another environment never block. With no
//! environment known, every chat run counts.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};
use serde::Serialize;

/// Counts of the work that blocks a change of chat server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockingWork {
    pub live_runs: u32,
    pub pending_cleanups: u32,
}

impl BlockingWork {
    /// True when a mode change, Disconnect, or Connect to another server
    /// must be refused.
    pub fn blocks(&self) -> bool {
        self.live_runs > 0 || self.pending_cleanups > 0
    }
}

/// `r` is this environment's (or not yet tied to one); `?1` is the id.
const THIS_ENVIRONMENT: &str =
    "r.host = 't3_thread' AND (?1 IS NULL OR r.t3_environment_id IS NULL OR r.t3_environment_id = ?1)";

/// Counts the work that blocks for `environment_id`. Cleanups count only
/// while `host_ready`: otherwise they stay journalled for that environment.
pub async fn blocking_work(
    database: &DatabaseConnection,
    environment_id: Option<&str>,
    host_ready: bool,
) -> Result<BlockingWork, DbErr> {
    let live_runs = count(
        database,
        &format!(
            "SELECT COUNT(*) FROM agent_runs r WHERE {THIS_ENVIRONMENT}
             AND (r.ended_at IS NULL OR EXISTS (
                 SELECT 1 FROM runs_launch_effects e
                 WHERE e.agent_run_id = r.id AND e.state IN ('prepared', 'leased')))"
        ),
        environment_id,
    )
    .await?;
    let pending_cleanups = if host_ready {
        count(
            database,
            &format!(
                "SELECT COUNT(*) FROM t3_cleanup_journal j
                 JOIN agent_runs r ON r.id = j.agent_run_id
                 WHERE j.state IN ('pending', 'interrupted') AND {THIS_ENVIRONMENT}"
            ),
            environment_id,
        )
        .await?
    } else {
        0
    };
    Ok(BlockingWork {
        live_runs,
        pending_cleanups,
    })
}

async fn count(
    database: &DatabaseConnection,
    sql: &str,
    environment_id: Option<&str>,
) -> Result<u32, DbErr> {
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            sql,
            [environment_id.map(str::to_owned).into()],
        ))
        .await?;
    let total = row
        .map(|row| row.try_get_by_index::<i64>(0))
        .transpose()?
        .unwrap_or(0);
    Ok(u32::try_from(total).unwrap_or(u32::MAX))
}

#[cfg(test)]
#[path = "blocking_work_tests.rs"]
mod tests;

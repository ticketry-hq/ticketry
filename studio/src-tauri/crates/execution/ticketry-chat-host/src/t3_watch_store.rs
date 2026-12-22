//! The chat runs the watcher reads, and its cursor on each.
//!
//! Only runs whose launch effect is applied are watched: before settlement a
//! thread may not exist yet, and its 404 must never end the run.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, QueryResult, Statement};

use crate::lifecycle_mapping::WatchCursor;

/// One watched chat run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WatchedRun {
    pub(crate) id: String,
    pub(crate) issue_id: String,
    pub(crate) project_id: String,
    pub(crate) thread_id: String,
    /// `task` for a ticket chat, `instant` for a Conversation.
    pub(crate) scope: String,
    pub(crate) cursor: WatchCursor,
    pub(crate) lifecycle_state: Option<String>,
    pub(crate) lifecycle_updated_at: Option<String>,
    pub(crate) ended_at: Option<String>,
    pub(crate) closed_at: Option<String>,
    pub(crate) reopened_at: Option<String>,
    pub(crate) settlement_state: Option<String>,
    pub(crate) settlement_generation: Option<String>,
    pub(crate) settlement_attempts: Option<i64>,
    pub(crate) outside_activity_at: Option<String>,
    /// The first turn ended before the agent reached Ticketry; the watcher
    /// checks again on every poll until it has (`first_turn_check`).
    pub(crate) first_turn_pending: bool,
}

const COLUMNS: &str = "r.id, r.issue_id, e.project_id, r.t3_thread_id, r.t3_watch_ordinal,
     r.t3_watch_sequence, r.lifecycle_state, r.ended_at, r.t3_outside_activity_at,
     r.lifecycle_updated_at, r.scope, r.t3_first_turn_pending_at IS NOT NULL,
     r.closed_at, r.reopened_at, j.state, j.generation, j.attempts";

const SETTLED: &str = "FROM agent_runs r
     JOIN runs_launch_effects e ON e.agent_run_id = r.id AND e.state = 'applied'
     LEFT JOIN t3_thread_settle_journal j ON j.agent_run_id = r.id
     WHERE r.host = 't3_thread' AND r.t3_thread_id IS NOT NULL";

/// Every live chat run of `environment_id` whose launch has settled. Runs of
/// another chat server's environment are never read: their threads 404 here.
pub(crate) async fn live_runs(
    database: &impl ConnectionTrait,
    environment_id: &str,
) -> Result<Vec<WatchedRun>, DbErr> {
    select(
        database,
        format!(
            "SELECT {COLUMNS} {SETTLED} AND r.t3_environment_id = ? AND r.ended_at IS NULL
             ORDER BY r.started_at"
        ),
        vec![environment_id.into()],
    )
    .await
}

/// The `limit` most recently ended, closed or reopened chat runs of `environment_id`.
pub(crate) async fn ended_runs(
    database: &impl ConnectionTrait,
    environment_id: &str,
    limit: u64,
) -> Result<Vec<WatchedRun>, DbErr> {
    select(
        database,
        format!(
            "SELECT {COLUMNS} {SETTLED} AND r.t3_environment_id = ? AND r.ended_at IS NOT NULL
             ORDER BY MAX(COALESCE(julianday(r.ended_at), 0),
                          COALESCE(julianday(r.closed_at), 0),
                          COALESCE(julianday(r.reopened_at), 0)) DESC,
                      r.id LIMIT ?"
        ),
        vec![environment_id.into(), (limit as i64).into()],
    )
    .await
}

/// The run a settlement drain must check even outside the watched list.
pub(crate) async fn ended_run(
    database: &impl ConnectionTrait,
    environment_id: &str,
    run_id: &str,
) -> Result<Option<WatchedRun>, DbErr> {
    Ok(select(
        database,
        format!(
            "SELECT {COLUMNS} {SETTLED} AND r.t3_environment_id = ?
                 AND r.ended_at IS NOT NULL AND r.id = ?"
        ),
        vec![environment_id.into(), run_id.into()],
    )
    .await?
    .into_iter()
    .next())
}

/// Stores where the watcher stands on `run_id`.
pub(crate) async fn save_cursor(
    database: &impl ConnectionTrait,
    run_id: &str,
    cursor: &WatchCursor,
) -> Result<(), DbErr> {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET t3_watch_ordinal = ?, t3_watch_sequence = ? WHERE id = ?",
            [cursor.ordinal.into(), cursor.sequence.into(), run_id.into()],
        ))
        .await?;
    Ok(())
}

async fn select(
    database: &impl ConnectionTrait,
    sql: String,
    values: Vec<sea_orm::Value>,
) -> Result<Vec<WatchedRun>, DbErr> {
    let rows = database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            sql,
            values,
        ))
        .await?;
    rows.iter().map(watched).collect()
}

fn watched(row: &QueryResult) -> Result<WatchedRun, DbErr> {
    let lifecycle_state: Option<String> = row.try_get_by_index(6)?;
    Ok(WatchedRun {
        id: row.try_get_by_index(0)?,
        issue_id: row.try_get_by_index(1)?,
        project_id: row.try_get_by_index(2)?,
        thread_id: row.try_get_by_index(3)?,
        cursor: WatchCursor {
            ordinal: row.try_get_by_index::<Option<i64>>(4)?.unwrap_or(0),
            sequence: row.try_get_by_index(5)?,
            started: lifecycle_state.is_some(),
        },
        lifecycle_state,
        ended_at: row.try_get_by_index(7)?,
        outside_activity_at: row.try_get_by_index(8)?,
        lifecycle_updated_at: row.try_get_by_index(9)?,
        scope: row.try_get_by_index(10)?,
        first_turn_pending: row.try_get_by_index(11)?,
        closed_at: row.try_get_by_index(12)?,
        reopened_at: row.try_get_by_index(13)?,
        settlement_state: row.try_get_by_index(14)?,
        settlement_generation: row.try_get_by_index(15)?,
        settlement_attempts: row.try_get_by_index(16)?,
    })
}

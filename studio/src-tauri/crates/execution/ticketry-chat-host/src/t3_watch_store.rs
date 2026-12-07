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
    pub(crate) cursor: WatchCursor,
    pub(crate) lifecycle_state: Option<String>,
    pub(crate) ended_at: Option<String>,
    pub(crate) outside_activity_at: Option<String>,
}

const COLUMNS: &str = "r.id, r.issue_id, e.project_id, r.t3_thread_id, r.t3_watch_ordinal,
     r.t3_watch_sequence, r.lifecycle_state, r.ended_at, r.t3_outside_activity_at";

const SETTLED: &str = "FROM agent_runs r
     JOIN runs_launch_effects e ON e.agent_run_id = r.id AND e.state = 'applied'
     WHERE r.host = 't3_thread' AND r.t3_thread_id IS NOT NULL";

/// Every live chat run whose launch has settled.
pub(crate) async fn live_runs(database: &impl ConnectionTrait) -> Result<Vec<WatchedRun>, DbErr> {
    select(
        database,
        format!("SELECT {COLUMNS} {SETTLED} AND r.ended_at IS NULL ORDER BY r.started_at"),
        Vec::new(),
    )
    .await
}

/// The `limit` most recently ended chat runs.
pub(crate) async fn ended_runs(
    database: &impl ConnectionTrait,
    limit: u64,
) -> Result<Vec<WatchedRun>, DbErr> {
    select(
        database,
        format!(
            "SELECT {COLUMNS} {SETTLED} AND r.ended_at IS NOT NULL
             ORDER BY r.ended_at DESC LIMIT ?"
        ),
        vec![(limit as i64).into()],
    )
    .await
}

/// Whether an End is journaled and not yet tried: the live poll's cue to run
/// recovery. A cleanup left `interrupted` waits for the slow tick.
pub(crate) async fn has_new_end_cleanup(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT EXISTS (SELECT 1 FROM t3_cleanup_journal WHERE state = 'pending')",
        ))
        .await?;
    Ok(row
        .map(|row| row.try_get_by_index::<i64>(0))
        .transpose()?
        .unwrap_or(0)
        != 0)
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
    })
}

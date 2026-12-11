//! The chat runs the watcher reads, and its cursor on each.
//!
//! A settled launch or the exact published destination of a Board Move
//! supplies provenance. A prepared thread must never end a run via a 404.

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
    pub(crate) outside_activity_at: Option<String>,
    /// The first turn ended before the agent reached Ticketry; the watcher
    /// checks again on every poll until it has (`first_turn_check`).
    pub(crate) first_turn_pending: bool,
}

const COLUMNS: &str =
    "r.id, r.issue_id, COALESCE(e.project_id, i.project_id), r.t3_thread_id, r.t3_watch_ordinal,
     r.t3_watch_sequence, r.lifecycle_state, r.ended_at, r.t3_outside_activity_at,
     r.lifecycle_updated_at, r.scope, r.t3_first_turn_pending_at IS NOT NULL";

const SETTLED: &str = "FROM agent_runs r
     LEFT JOIN runs_launch_effects e ON e.agent_run_id = r.id AND e.state = 'applied'
     LEFT JOIN worktracker_issue i ON i.id = r.issue_id AND e.agent_run_id IS NULL
     WHERE r.host = 't3_thread' AND r.t3_thread_id IS NOT NULL
       AND (e.agent_run_id IS NOT NULL OR (r.scope = 'task' AND i.id IS NOT NULL AND EXISTS (
           SELECT 1 FROM board_chat_move_receipts m
           WHERE m.phase = 'settled' AND m.destination_run_id = r.id
             AND m.destination_environment_id = r.t3_environment_id
             AND m.destination_thread_id = r.t3_thread_id
             AND m.workflow_chat = r.workflow_chat
             AND (m.issue_id = r.issue_id OR (
                 length(replace(m.issue_id, '-', '')) = 32
                 AND lower(replace(m.issue_id, '-', '')) NOT GLOB '*[^0-9a-f]*'
                 AND lower(replace(m.issue_id, '-', '')) = lower(replace(r.issue_id, '-', ''))
             ))
       )))";

/// Every settled live chat run of `environment_id`. Runs of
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

/// The `limit` most recently ended chat runs of `environment_id`.
pub(crate) async fn ended_runs(
    database: &impl ConnectionTrait,
    environment_id: &str,
    limit: u64,
) -> Result<Vec<WatchedRun>, DbErr> {
    select(
        database,
        format!(
            "SELECT {COLUMNS} {SETTLED} AND r.t3_environment_id = ? AND r.ended_at IS NOT NULL
             ORDER BY r.ended_at DESC LIMIT ?"
        ),
        vec![environment_id.into(), (limit as i64).into()],
    )
    .await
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store;

    #[tokio::test]
    async fn only_a_published_exact_move_destination_is_watched_without_a_launch() {
        let (_directory, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "imported", "local-env", Some("imported-thread"))
            .await;
        database
            .execute_unprepared(
                "UPDATE agent_runs SET scope = 'task' WHERE id = 'imported';
             INSERT INTO board_chat_move_receipts (
                 operation_id, issue_id, source_mac_id, source_run_id,
                 source_environment_id, source_thread_id, destination_mac_id,
                 destination_run_id, destination_environment_id, destination_thread_id,
                 workflow_chat, phase
             ) VALUES
              ('op', 'module-1', 'source', 'prior', 'source-env', 'prior-thread',
               'local', 'imported', 'local-env', 'different-thread', 0, 'prepared')",
            )
            .await
            .unwrap();
        assert!(live_runs(&database, "local-env").await.unwrap().is_empty());

        database
            .execute_unprepared(
                "UPDATE board_chat_move_receipts SET phase = 'settled' WHERE operation_id = 'op'",
            )
            .await
            .unwrap();
        assert!(live_runs(&database, "local-env").await.unwrap().is_empty());

        database
            .execute_unprepared(
                "UPDATE board_chat_move_receipts
             SET destination_thread_id = 'imported-thread',
                 issue_id = (SELECT issue_id FROM agent_runs WHERE id = 'imported')
             WHERE operation_id = 'op'",
            )
            .await
            .unwrap();
        let runs = live_runs(&database, "local-env").await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].thread_id, "imported-thread");
        assert_eq!(runs[0].project_id, test_store::PROJECT);
        assert!(live_runs(&database, "source-env").await.unwrap().is_empty());

        database
            .execute_unprepared(
                "UPDATE agent_runs SET ended_at = '2026-12-10T00:00:00Z' WHERE id = 'imported'",
            )
            .await
            .unwrap();
        assert!(live_runs(&database, "local-env").await.unwrap().is_empty());
        assert_eq!(
            ended_runs(&database, "local-env", 5).await.unwrap()[0].id,
            "imported"
        );
    }
}

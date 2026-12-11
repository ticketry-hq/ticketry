use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, DbErr, SqliteTransactionMode, Statement,
    TransactionOptions, TransactionTrait,
};

pub const REFUSAL_MIGRATION_ID: &str = "20261210-0089-board-chat-move-refusals";
pub const AUTHORITY_MIGRATION_ID: &str = "20261210-0088-board-chat-move-authority";

const CREATE: &str = "CREATE TABLE IF NOT EXISTS board_chat_move_receipts (
    operation_id TEXT NOT NULL PRIMARY KEY,
    issue_id TEXT NOT NULL,
    source_mac_id TEXT NOT NULL,
    source_run_id TEXT NOT NULL,
    source_environment_id TEXT NOT NULL,
    source_thread_id TEXT NOT NULL,
    destination_mac_id TEXT NOT NULL,
    destination_run_id TEXT NOT NULL,
    destination_environment_id TEXT NOT NULL,
    destination_thread_id TEXT NOT NULL,
    workflow_chat INTEGER NOT NULL CHECK (workflow_chat IN (0, 1)),
    phase TEXT NOT NULL DEFAULT 'settled' CHECK (phase IN ('prepared', 'settled', 'failed')),
    launch_request_id TEXT UNIQUE,
    requester_person_id TEXT,
    requires_remote_launch_consent INTEGER CHECK (requires_remote_launch_consent IN (0, 1)),
    failure_before_launch TEXT CHECK (length(failure_before_launch) BETWEEN 1 AND 512),
    CHECK ((requester_person_id IS NULL) = (requires_remote_launch_consent IS NULL)),
    CHECK (requester_person_id IS NULL OR launch_request_id IS NOT NULL),
    CHECK (source_mac_id <> destination_mac_id),
    UNIQUE (destination_mac_id, destination_run_id)
)";

/// Upgrade the local receipt before launch recovery runs. Legacy pending
/// ordinary launches keep their request identity but lack authority, so
/// recovery cannot send any new provider work for them.
pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let tx = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    let columns = tx
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT name FROM pragma_table_info('board_chat_move_receipts')",
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get::<String>("", "name"))
        .collect::<Result<Vec<_>, _>>()?;
    let has_column = |name: &str| columns.iter().any(|column| column == name);
    let legacy = !columns.is_empty() && !has_column("launch_request_id");
    if legacy {
        tx.execute_unprepared(
            "ALTER TABLE board_chat_move_receipts RENAME TO board_chat_move_receipts_legacy",
        )
        .await?;
    }
    tx.execute_unprepared(CREATE).await?;
    if legacy {
        let (phase, request_id, refusal, join) = if has_column("phase") {
            (
                "CASE WHEN m.phase = 'prepared' AND e.request_id IS NULL THEN 'failed' ELSE m.phase END",
                "e.request_id",
                "CASE WHEN m.phase = 'prepared' AND e.request_id IS NULL THEN
                    'The earlier Move did not prepare a fresh destination chat.' END",
                "LEFT JOIN runs_launch_effects e ON e.agent_run_id = m.destination_run_id AND m.phase = 'prepared'",
            )
        } else {
            ("'settled'", "NULL", "NULL", "")
        };
        tx.execute_unprepared(&format!(
            "INSERT INTO board_chat_move_receipts (
                 operation_id, issue_id, source_mac_id, source_run_id,
                 source_environment_id, source_thread_id, destination_mac_id,
                 destination_run_id, destination_environment_id, destination_thread_id,
                 workflow_chat, phase, launch_request_id, failure_before_launch
             ) SELECT m.operation_id, m.issue_id, m.source_mac_id, m.source_run_id,
                 m.source_environment_id, m.source_thread_id, m.destination_mac_id,
                 m.destination_run_id, m.destination_environment_id, m.destination_thread_id,
                 m.workflow_chat, {phase}, {request_id}, {refusal}
               FROM board_chat_move_receipts_legacy m {join};
             DROP TABLE board_chat_move_receipts_legacy",
        ))
        .await?;
    } else if !columns.is_empty() && !has_column("failure_before_launch") {
        tx.execute_unprepared(
            "ALTER TABLE board_chat_move_receipts ADD COLUMN failure_before_launch TEXT
             CHECK (length(failure_before_launch) BETWEEN 1 AND 512)",
        )
        .await?;
        tx.execute_unprepared(
            "UPDATE board_chat_move_receipts
             SET phase = 'failed',
                 failure_before_launch = 'The earlier Move did not prepare a fresh destination chat.'
             WHERE phase = 'prepared' AND launch_request_id IS NULL
               AND NOT EXISTS (
                   SELECT 1 FROM runs_launch_effects e
                   WHERE e.agent_run_id = board_chat_move_receipts.destination_run_id
               )",
        )
        .await?;
    }
    tx.execute_unprepared(
        "CREATE UNIQUE INDEX IF NOT EXISTS board_chat_move_source_active
         ON board_chat_move_receipts (source_mac_id, source_run_id) WHERE phase <> 'failed'",
    )
    .await?;
    tx.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{Database, EntityTrait, Schema};
    use ticketry_entities::{launch_effect, BoardChatMoveReceiptEntity};

    #[tokio::test]
    async fn upgrades_existing_receipts_without_granting_legacy_launch_authority() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        // The old receipt included no launch request, Person or confirmation side.
        database
            .execute_unprepared(
                "CREATE TABLE board_chat_move_receipts (
                    operation_id TEXT PRIMARY KEY, issue_id TEXT, source_mac_id TEXT,
                    source_run_id TEXT, source_environment_id TEXT, source_thread_id TEXT,
                    destination_mac_id TEXT, destination_run_id TEXT,
                    destination_environment_id TEXT, destination_thread_id TEXT,
                    workflow_chat INTEGER, phase TEXT, UNIQUE (source_mac_id, source_run_id)
                 );
                 INSERT INTO board_chat_move_receipts VALUES
                    ('move', 'ticket', 'source', 'original', 'source-env', 'old-thread',
                     'destination', 'fresh', 'dest-env', '', 1, 'prepared'),
                    ('orphan', 'ticket', 'source', 'orphan-source', 'source-env', 'orphan-thread',
                     'destination', 'orphan-destination', 'dest-env', '', 0, 'prepared');",
            )
            .await
            .unwrap();
        let table = Schema::new(DbBackend::Sqlite).create_table_from_entity(launch_effect::Entity);
        database
            .execute_raw(DbBackend::Sqlite.build(&table))
            .await
            .unwrap();
        let request_id = uuid::Uuid::new_v4().to_string();
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO runs_launch_effects (
                effect_id, intent_version, agent_run_id, request_id, project_id, issue_id,
                scope, target_kind, target_id, host, state, attempt_count, created_at, updated_at
             ) VALUES ('effect', 1, 'fresh', ?, 'board', 'ticket', 'task', 'task', 'ticket',
                       't3_thread', 'prepared', 0, '', '')",
                [request_id.as_str().into()],
            ))
            .await
            .unwrap();
        install(&database).await.unwrap();
        install(&database).await.unwrap();
        let row = BoardChatMoveReceiptEntity::find_by_id("move")
            .one(&database)
            .await
            .unwrap()
            .unwrap();
        let orphan = BoardChatMoveReceiptEntity::find_by_id("orphan")
            .one(&database)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(orphan.phase, "failed");
        assert!(orphan.failure_before_launch.is_some());
        assert_eq!(row.source_thread_id, "old-thread");
        assert_eq!(row.launch_request_id.as_deref(), Some(request_id.as_str()));
        assert_eq!(
            crate::board_launch_start_refusal(&database, &request_id)
                .await
                .unwrap(),
            Some(crate::BoardLaunchStartRefusal::Permanent(
                "board_move_launch_authority_missing"
            ))
        );
    }
    #[tokio::test]
    async fn upgrades_receipts_from_before_the_phase_column() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "CREATE TABLE board_chat_move_receipts (
                    operation_id TEXT PRIMARY KEY, issue_id TEXT, source_mac_id TEXT,
                    source_run_id TEXT, source_environment_id TEXT, source_thread_id TEXT,
                    destination_mac_id TEXT, destination_run_id TEXT,
                    destination_environment_id TEXT, destination_thread_id TEXT,
                    workflow_chat INTEGER
                 );
                 INSERT INTO board_chat_move_receipts VALUES
                    ('legacy', 'ticket', 'source', 'original', 'source-env', 'old-thread',
                     'destination', 'fresh', 'dest-env', 'new-thread', 0);",
            )
            .await
            .unwrap();
        install(&database).await.unwrap();
        let row = BoardChatMoveReceiptEntity::find_by_id("legacy")
            .one(&database)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.phase, "settled");
        assert_eq!(row.destination_thread_id, "new-thread");
    }
}

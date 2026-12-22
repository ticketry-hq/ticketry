use sea_orm::{Database, TransactionTrait};

use super::*;
use crate::{install_chat_journal_schema, reopen_chat_run_in, ReopenChatCondition};

async fn store() -> DatabaseConnection {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE agent_runs (
                 id TEXT PRIMARY KEY, host TEXT NOT NULL DEFAULT 't3_thread',
                 t3_environment_id TEXT DEFAULT 'env', t3_thread_id TEXT DEFAULT 'thread-1',
                 closed_at TEXT DEFAULT '2026-12-09T00:00:00Z',
                 closed_by TEXT DEFAULT 'person', reopened_at TEXT
             );
             INSERT INTO agent_runs (id) VALUES ('run');",
        )
        .await
        .unwrap();
    install_chat_journal_schema(&database).await.unwrap();
    let transaction = database.begin().await.unwrap();
    record_thread_settlement_in(&transaction, "run", "2026-12-09T00:00:00Z")
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    database
}

async fn due(database: &DatabaseConnection) -> Vec<ThreadSettlement> {
    due_thread_settlements(database, "env").await.unwrap()
}

#[tokio::test]
async fn due_rows_report_cleanup_on_their_own_environment() {
    let database = store().await;
    assert_eq!(due(&database).await.len(), 1);
    assert!(due_thread_settlements(&database, "foreign")
        .await
        .unwrap()
        .is_empty());
    for state in ["pending", "interrupted", "confirmed"] {
        database
            .execute_unprepared(&format!(
                "INSERT INTO t3_cleanup_journal (agent_run_id, state, updated_at)
                 VALUES ('run', '{state}', 'now')
                 ON CONFLICT (agent_run_id) DO UPDATE SET state = excluded.state;"
            ))
            .await
            .unwrap();
        let row = due(&database).await.remove(0);
        assert_eq!(row.cleanup_pending, state != "confirmed");
    }
}

#[tokio::test]
async fn a_refusal_advances_the_attempt_and_a_failed_row_can_only_be_observed() {
    let database = store().await;
    let original = due(&database).await.remove(0);
    assert!(
        refuse_thread_settlement(&database, &original, Some("2099-01-01T00:00:00Z"))
            .await
            .unwrap()
    );
    assert!(due(&database).await.is_empty());
    assert!(!complete_thread_settlement(&database, &original)
        .await
        .unwrap());
    database
        .execute_unprepared("UPDATE t3_thread_settle_journal SET next_attempt_at = NULL")
        .await
        .unwrap();
    let retry = due(&database).await.remove(0);
    assert_eq!(retry.generation, original.generation);
    assert_eq!(retry.attempts, 1);
    assert!(refuse_thread_settlement(&database, &retry, None)
        .await
        .unwrap());
    let failed = due(&database).await.remove(0);
    assert!(failed.failed);
    assert_eq!(failed.attempts, 2);
    assert!(!refuse_thread_settlement(&database, &failed, None)
        .await
        .unwrap());
    assert!(complete_thread_settlement(&database, &failed)
        .await
        .unwrap());
    assert!(due(&database).await.is_empty());
}

#[tokio::test]
async fn reopen_clears_the_marker_and_debt_and_fences_a_later_close() {
    let database = store().await;
    let previous = due(&database).await.remove(0);
    let transaction = database.begin().await.unwrap();
    assert!(!reopen_chat_run_in(
        &transaction,
        "run",
        "2026-12-09T00:00:00Z",
        ReopenChatCondition::AfterClose,
    )
    .await
    .unwrap());
    let reopened = "2026-12-09T01:00:00Z";
    assert!(reopen_chat_run_in(
        &transaction,
        "run",
        reopened,
        ReopenChatCondition::Settlement(&previous),
    )
    .await
    .unwrap());
    transaction.commit().await.unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT closed_at, closed_by, reopened_at FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<Option<String>>("", "closed_at").unwrap(),
        None
    );
    assert_eq!(
        row.try_get::<Option<String>>("", "closed_by").unwrap(),
        None
    );
    assert_eq!(row.try_get::<String>("", "reopened_at").unwrap(), reopened);
    assert!(!thread_settlement_is_current(&database, &previous)
        .await
        .unwrap());
    assert!(due(&database).await.is_empty());

    let transaction = database.begin().await.unwrap();
    transaction
        .execute_unprepared(
            "UPDATE agent_runs SET closed_at = '2026-12-09T02:00:00Z', closed_by = 'person'",
        )
        .await
        .unwrap();
    record_thread_settlement_in(&transaction, "run", "2026-12-09T02:00:00Z")
        .await
        .unwrap();
    assert!(!reopen_chat_run_in(
        &transaction,
        "run",
        "2026-12-09T03:00:00Z",
        ReopenChatCondition::Settlement(&previous),
    )
    .await
    .unwrap());
    transaction.commit().await.unwrap();
    assert!(!remove_thread_settlement(&database, &previous)
        .await
        .unwrap());
    let current = due(&database).await.remove(0);
    assert_ne!(current.generation, previous.generation);
    assert!(remove_thread_settlement(&database, &current).await.unwrap());
}

//! Settling a Workspace Operation while another connection writes.
//!
//! The journal shares its SQLite file with every other Ticketry writer, such
//! as the resume point saved when a person opens a work item. Its in-process
//! write lock orders journal callers only. A settlement that read the
//! operation and only then asked for the write lock failed at once whenever
//! another connection committed in between, and `+ Worktree` then reported
//! "Workspace Operation storage failed" for a checkout Git had already made.
//! A settlement must instead wait its turn, as the store's busy timeout
//! promises every writer.

use std::time::Duration;

use sea_orm::{
    ConnectionTrait, Database, DatabaseConnection, SqliteTransactionMode, TransactionOptions,
    TransactionTrait,
};
use serde_json::json;
use ticketry_workspace_runtime::{
    install_workspace_operations, WorkspaceOperationIntent, WorkspaceOperationJournal,
    WorkspaceOperationKind, WorkspaceOperationOutcome,
};

const OPERATION: &str = "00000000-0000-0000-0000-000000000001";
const HOLD: Duration = Duration::from_millis(200);

async fn connect(path: &std::path::Path) -> DatabaseConnection {
    Database::connect(format!("sqlite:{}?mode=rwc", path.display()))
        .await
        .unwrap()
}

async fn execute(database: &impl ConnectionTrait, sql: &str) {
    database.execute_unprepared(sql).await.unwrap();
}

#[tokio::test]
async fn settling_waits_for_another_connection_that_is_writing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state.db");
    let database = connect(&path).await;
    // Ticketry's store runs in WAL mode, where a reader can hold a snapshot
    // while another connection writes.
    execute(&database, "PRAGMA journal_mode=WAL").await;
    execute(&database, "CREATE TABLE other_writer (value TEXT)").await;
    install_workspace_operations(&database).await.unwrap();
    let journal = WorkspaceOperationJournal::new(database.clone());
    journal
        .prepare(WorkspaceOperationIntent {
            operation_id: OPERATION.to_owned(),
            kind: WorkspaceOperationKind::WorktreeCreate,
            intent_version: 2,
            resource_key: "worktree/settle-contention".to_owned(),
            payload: json!({ "branch": "wt/CDN-1-settle-contention" }),
        })
        .await
        .unwrap();
    journal.claim(OPERATION, "worker-a", 60).await.unwrap();

    // Another writer, on its own connection, holds the write lock and commits
    // while the settlement is under way.
    let other = connect(&path).await;
    let writing = other
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await
        .unwrap();
    execute(&writing, "INSERT INTO other_writer (value) VALUES ('resume point')").await;
    let committer = tokio::spawn(async move {
        tokio::time::sleep(HOLD).await;
        writing.commit().await.unwrap();
    });

    let settled = journal
        .settle(
            OPERATION,
            "worker-a",
            WorkspaceOperationOutcome::Applied {
                result: json!({ "branch": "wt/CDN-1-settle-contention" }),
                evidence: json!({ "adopted": false }),
            },
        )
        .await;
    committer.await.unwrap();

    let settled = settled.expect("settlement waits for the other writer instead of failing");
    assert!(settled.settled);
    assert_eq!(settled.operation.state, "applied");
    let durable = journal.find(OPERATION).await.unwrap().unwrap();
    assert_eq!(durable.state, "applied");
}

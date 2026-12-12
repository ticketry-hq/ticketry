//! Recording an Automation Attempt outcome while another connection writes.
//!
//! The Runs store shares its WAL SQLite file with every other Ticketry
//! writer. An outcome that read the attempt and only then asked for the write
//! lock failed at once with "database is locked" whenever another connection
//! committed in between, leaving the attempt `pending` forever. Recording an
//! outcome must instead wait its turn, as the store's busy timeout promises
//! every writer.

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

use std::time::Duration;

use sea_orm::{
    ConnectionTrait, Database, DbBackend, SqliteTransactionMode, Statement, TransactionOptions,
    TransactionTrait,
};
use ticketry_runs::{AttemptOutcome, RunsServices};

const ATTEMPT: &str = "66666666666666666666666666666666";
const HOLD: Duration = Duration::from_millis(200);

#[tokio::test]
async fn recording_an_outcome_waits_for_another_connection_that_is_writing() {
    let (directory, database) = fixture::open().await;
    database
        .execute_unprepared("PRAGMA journal_mode=WAL")
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "INSERT INTO automation_attempts (id, transition_id, issue_id, from_state_id,
               to_state_id, workflow_revision, status, created_at, updated_at)
             VALUES ('{ATTEMPT}', '77777777777777777777777777777777', '{task}',
               '88888888888888888888888888888888', '99999999999999999999999999999999',
               1, 'pending', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            task = fixture::TASK,
        ))
        .await
        .unwrap();

    // Another writer, on its own connection, holds the write lock and commits
    // while the outcome is being recorded.
    let other = Database::connect(format!(
        "sqlite:{}?mode=rw",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    let writing = other
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await
        .unwrap();
    writing
        .execute_unprepared("UPDATE worktracker_issue SET type=type")
        .await
        .unwrap();
    let committer = tokio::spawn(async move {
        tokio::time::sleep(HOLD).await;
        writing.commit().await.unwrap();
    });

    let services = RunsServices::new(database.clone());
    let recorded = services
        .attempts()
        .record_outcome(
            ATTEMPT,
            AttemptOutcome::Failed {
                error: "handoff failed".to_owned(),
                failure: serde_json::json!({ "code": "handoff_delivery_failed" }),
                retryable: true,
            },
        )
        .await;
    committer.await.unwrap();

    let recorded = recorded.expect("the outcome waits for the other writer instead of failing");
    assert_eq!(recorded.status, "failed");
    let durable = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("SELECT status FROM automation_attempts WHERE id = '{ATTEMPT}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "status")
        .unwrap();
    assert_eq!(durable, "failed");
}

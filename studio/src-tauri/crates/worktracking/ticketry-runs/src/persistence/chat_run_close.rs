//! One transaction that closes a chat run: a live chat is ended
//! exactly as `chat_run_end` ends it (with a person stop), then
//! `closed_at` is set and an `agent_run.terminal_activity` frame carries the
//! mark to every watcher. A closed run leaves the Conversations rows and the
//! ticket's Chat tab. Its T3 thread becomes owed for settlement, which the
//! chat host drains after End cleanup.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, SqliteTransactionMode,
    Statement, TransactionOptions, TransactionTrait,
};
use serde_json::json;

use super::chat_run_end::end_live_in;
use super::thread_settlement::record_thread_settlement_in;
use super::{
    run_holding_in, timestamp, work_item_scope, EndOfLifeOrigin, NewStatusEvent,
    RunsPersistenceError, RunsPersistenceErrorCode, RunsServices,
};

/// Closes a chat run: ends it as [`super::end_chat_run`] does with a person stop
/// when it is still live, then stamps the person's close and records settlement
/// debt if the run has a T3 thread, all in one transaction. A
/// closed run leaves the Conversations list and the ticket's Chat tab until
/// outside activity in T3 Code clears the mark. The caller refuses terminal
/// runs; this only writes. A run already closed when the transaction reads
/// it (a concurrent close won the race) is left as it is.
///
/// The same transaction appends an `agent_run.terminal_activity` frame
/// carrying the run's holding read after the mark, so every watcher learns
/// `closed_at`, and it follows (and so overrides) the end's own frame.
pub async fn close_chat_run(
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    let runs = RunsServices::new(database.clone());
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await?;
    let row = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT ended_at IS NOT NULL AS ended, closed_at IS NOT NULL AS closed, issue_id
             FROM agent_runs WHERE id = ?",
            [agent_run_id.into()],
        ))
        .await?
        .ok_or_else(|| {
            RunsPersistenceError::new(RunsPersistenceErrorCode::NotFound, "Unknown Agent Run.")
        })?;
    if row.try_get::<bool>("", "closed")? {
        transaction.commit().await?;
        return Ok(());
    }
    let ended = row.try_get::<bool>("", "ended")?;
    let issue_id = row.try_get::<String>("", "issue_id")?;
    if !ended {
        end_live_in(
            &transaction,
            &runs,
            agent_run_id,
            EndOfLifeOrigin::PersonStopAction,
            None,
        )
        .await?;
    }
    let closed_at = timestamp::database_now();
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET closed_at = ?, closed_by = 'person' WHERE id = ?",
            [closed_at.clone().into(), agent_run_id.into()],
        ))
        .await?;
    record_thread_settlement_in(&transaction, agent_run_id, &closed_at).await?;
    append_closed_frame(&transaction, &runs, agent_run_id, &issue_id, &closed_at).await?;
    transaction.commit().await?;
    runs.lifecycle().events().wake_committed();
    Ok(())
}

/// Appends the close's `agent_run.terminal_activity` frame with the run's
/// holding as it stands after the mark. A run whose work item is gone has no
/// project to stream to and appends nothing.
pub(crate) async fn append_closed_frame(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    agent_run_id: &str,
    issue_id: &str,
    closed_at: &str,
) -> Result<(), RunsPersistenceError> {
    append_chat_activity_frame(
        transaction,
        runs,
        agent_run_id,
        issue_id,
        closed_at,
        "closed",
    )
    .await
}

pub(crate) async fn append_chat_activity_frame(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    agent_run_id: &str,
    issue_id: &str,
    at: &str,
    activity: &str,
) -> Result<(), RunsPersistenceError> {
    let Some(project_id) = work_item_scope::project_id(transaction, issue_id).await? else {
        return Ok(());
    };
    let holding = run_holding_in(transaction, agent_run_id, at).await?;
    let payload = json!({"type": activity, "at": at, "run": holding});
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    runs.lifecycle()
        .events()
        .append(
            transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id: &project_id,
                event_kind: "agent_run.terminal_activity",
                payload_version: 1,
                subject_kind: "agent_run",
                subject_id: agent_run_id,
                agent_run_id: Some(agent_run_id),
                automation_attempt_id: None,
                work_item_id: Some(issue_id),
                payload: &payload,
            },
        )
        .await?;
    Ok(())
}

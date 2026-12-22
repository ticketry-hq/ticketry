//! Record a settled chat after the watcher has validated its observation.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};

use super::chat_run_close::append_closed_frame;
use super::{timestamp, RunsPersistenceError, RunsServices};

/// Records a confirmed T3 settlement for an ended chat, using the same closed
/// frame as a person's close. A closed chat with no journal is adopted without
/// emitting another close. The caller holds an immediate transaction and has
/// validated the run and close generation against its observation.
pub async fn record_confirmed_chat_settlement_in(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    agent_run_id: &str,
    issue_id: &str,
    settled_at: Option<&str>,
) -> Result<(), RunsPersistenceError> {
    let at = settled_at
        .and_then(|at| timestamp::normalize(at).ok())
        .unwrap_or_else(timestamp::database_now);
    let inserted = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO t3_thread_settle_journal (agent_run_id, generation, state, updated_at)
             SELECT id, ?, 'settled', ? FROM agent_runs WHERE id = ?
                AND host = 't3_thread' AND ended_at IS NOT NULL AND t3_thread_id IS NOT NULL
             ON CONFLICT (agent_run_id) DO NOTHING",
            [
                uuid::Uuid::new_v4().simple().to_string().into(),
                at.clone().into(),
                agent_run_id.into(),
            ],
        ))
        .await?;
    if inserted.rows_affected() != 1 {
        return Ok(());
    }
    let closed = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET closed_at = ?, closed_by = 't3'
             WHERE id = ? AND closed_at IS NULL",
            [at.clone().into(), agent_run_id.into()],
        ))
        .await?;
    if closed.rows_affected() == 1 {
        append_closed_frame(transaction, runs, agent_run_id, issue_id, &at).await?;
    }
    Ok(())
}

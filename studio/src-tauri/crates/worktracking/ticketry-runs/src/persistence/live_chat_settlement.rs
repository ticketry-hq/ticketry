//! A T3 settlement ends a live chat and records its close together.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, SqliteTransactionMode, Statement,
    TransactionOptions, TransactionTrait,
};

use super::watched_chat_settlement::record_confirmed_chat_settlement_in;
use super::{
    record_chat_cleanup_in, timestamp, EndOfLifeOrigin, RunsPersistenceError, RunsServices,
    TerminalFact, TerminalOutcome,
};

/// Applies settlement observed for a live chat's launched thread in its own
/// environment. If the run was ended or closed since the observation began,
/// leaves its terminal fact and close untouched.
pub async fn end_live_chat_for_settlement(
    database: &DatabaseConnection,
    agent_run_id: &str,
    environment_id: &str,
    thread_id: &str,
    settled_at: Option<&str>,
) -> Result<bool, RunsPersistenceError> {
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await?;
    let Some(run) = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT r.issue_id FROM agent_runs r
             WHERE r.id = ? AND r.host = 't3_thread'
               AND r.t3_environment_id = ? AND r.t3_thread_id = ?
               AND r.ended_at IS NULL AND r.closed_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM t3_thread_settle_journal j WHERE j.agent_run_id = r.id)
               AND EXISTS (SELECT 1 FROM runs_launch_effects e
                           WHERE e.agent_run_id = r.id AND e.state = 'applied')",
            [agent_run_id.into(), environment_id.into(), thread_id.into()],
        ))
        .await?
    else {
        transaction.commit().await?;
        return Ok(false);
    };
    let issue_id = run.try_get_by_index::<String>(0)?;
    let occurred_at = settled_at
        .and_then(|at| timestamp::normalize(at).ok())
        .unwrap_or_else(timestamp::database_now);
    let runs = RunsServices::new(database.clone());
    let acceptance = runs
        .lifecycle()
        .apply_terminal_fact_in_attributed(
            &transaction,
            TerminalFact {
                agent_run_id: agent_run_id.to_owned(),
                outcome: TerminalOutcome::Terminated,
                occurred_at,
                exit_code: None,
            },
            EndOfLifeOrigin::HostThreadSettled,
        )
        .await?;
    if acceptance.applied {
        record_chat_cleanup_in(&transaction, agent_run_id).await?;
        record_confirmed_chat_settlement_in(
            &transaction,
            &runs,
            agent_run_id,
            &issue_id,
            Some(&acceptance.occurred_at),
        )
        .await?;
    }
    transaction.commit().await?;
    if acceptance.applied {
        runs.lifecycle().events().wake_committed();
    }
    Ok(acceptance.applied)
}

//! The durable debt created when a person closes a chat with a T3 thread.

use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};

use super::{timestamp, RunsPersistenceError};

/// One generation and attempt of a closed chat's settlement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSettlement {
    pub agent_run_id: String,
    pub thread_id: String,
    pub closed_at: String,
    pub generation: String,
    pub attempts: i64,
    /// Failed rows can be confirmed from reads, but must never dispatch.
    pub failed: bool,
    /// End cleanup still owns interruption of the parent thread.
    pub cleanup_pending: bool,
}

impl ThreadSettlement {
    fn journal_state(&self) -> &'static str {
        if self.failed {
            "failed"
        } else {
            "owed"
        }
    }

    pub(crate) fn match_values(&self) -> Vec<sea_orm::Value> {
        vec![
            self.agent_run_id.clone().into(),
            self.generation.clone().into(),
            self.attempts.into(),
            self.journal_state().into(),
        ]
    }
}

pub(crate) const MATCH_ATTEMPT: &str =
    "agent_run_id = ? AND generation = ? AND attempts = ? AND state = ?";

pub(crate) async fn record_thread_settlement_in(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
    closed_at: &str,
) -> Result<(), RunsPersistenceError> {
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO t3_thread_settle_journal (agent_run_id, generation, state, updated_at)
             SELECT id, ?, 'owed', ? FROM agent_runs WHERE id = ? AND t3_thread_id IS NOT NULL
             ON CONFLICT (agent_run_id) DO UPDATE SET generation = excluded.generation,
                 state = 'owed', attempts = 0, next_attempt_at = NULL, updated_at = excluded.updated_at",
            [
                uuid::Uuid::new_v4().simple().to_string().into(),
                closed_at.into(),
                agent_run_id.into(),
            ],
        ))
        .await?;
    Ok(())
}

/// Lists the environment's due closes and failed closes eligible for read-only confirmation.
pub async fn due_thread_settlements(
    database: &DatabaseConnection,
    environment_id: &str,
) -> Result<Vec<ThreadSettlement>, RunsPersistenceError> {
    let rows = database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT j.agent_run_id, r.t3_thread_id, r.closed_at, j.generation, j.attempts,
                    j.state = 'failed' AS failed,
                    EXISTS (SELECT 1 FROM t3_cleanup_journal c
                        WHERE c.agent_run_id = j.agent_run_id
                            AND c.state IN ('pending', 'interrupted')) AS cleanup_pending
             FROM t3_thread_settle_journal j
             JOIN agent_runs r ON r.id = j.agent_run_id
             WHERE r.t3_environment_id = ? AND r.host = 't3_thread'
                 AND r.closed_at IS NOT NULL AND r.t3_thread_id IS NOT NULL
                 AND (j.state = 'failed' OR (j.state = 'owed' AND
                     (j.next_attempt_at IS NULL OR julianday(j.next_attempt_at) <= julianday(?))))
             ORDER BY j.updated_at, j.agent_run_id",
            [environment_id.into(), timestamp::database_now().into()],
        ))
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(ThreadSettlement {
                agent_run_id: row.try_get("", "agent_run_id")?,
                thread_id: row.try_get("", "t3_thread_id")?,
                closed_at: row.try_get("", "closed_at")?,
                generation: row.try_get("", "generation")?,
                attempts: row.try_get("", "attempts")?,
                failed: row.try_get("", "failed")?,
                cleanup_pending: row.try_get("", "cleanup_pending")?,
            })
        })
        .collect()
}

/// Checks the generation and attempt before the host sends a command.
pub async fn thread_settlement_is_current(
    database: &impl ConnectionTrait,
    settlement: &ThreadSettlement,
) -> Result<bool, RunsPersistenceError> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!("SELECT 1 FROM t3_thread_settle_journal WHERE {MATCH_ATTEMPT}"),
            settlement.match_values(),
        ))
        .await?
        .is_some())
}

/// Marks the exact settlement attempt confirmed by T3 reads.
pub async fn complete_thread_settlement(
    database: &DatabaseConnection,
    settlement: &ThreadSettlement,
) -> Result<bool, RunsPersistenceError> {
    let mut values = vec![timestamp::database_now().into()];
    values.extend(settlement.match_values());
    mutate_attempt(
        database,
        "UPDATE t3_thread_settle_journal SET state = 'settled', next_attempt_at = NULL, updated_at = ?",
        values,
    )
    .await
}

/// Removes the exact settlement attempt when its T3 thread is gone.
pub async fn remove_thread_settlement(
    database: &DatabaseConnection,
    settlement: &ThreadSettlement,
) -> Result<bool, RunsPersistenceError> {
    mutate_attempt(
        database,
        "DELETE FROM t3_thread_settle_journal",
        settlement.match_values(),
    )
    .await
}

/// Advances the exact attempt after a definite refusal. No retry time means failed.
pub async fn refuse_thread_settlement(
    database: &DatabaseConnection,
    settlement: &ThreadSettlement,
    next_attempt_at: Option<&str>,
) -> Result<bool, RunsPersistenceError> {
    if settlement.failed {
        return Ok(false);
    }
    let state = if next_attempt_at.is_some() {
        "owed"
    } else {
        "failed"
    };
    let mut values = vec![
        state.into(),
        next_attempt_at
            .map(timestamp::normalize)
            .transpose()?
            .into(),
        timestamp::database_now().into(),
    ];
    values.extend(settlement.match_values());
    mutate_attempt(
        database,
        "UPDATE t3_thread_settle_journal SET state = ?, attempts = attempts + 1,
             next_attempt_at = ?, updated_at = ?",
        values,
    )
    .await
}

async fn mutate_attempt(
    database: &DatabaseConnection,
    sql: &str,
    values: Vec<sea_orm::Value>,
) -> Result<bool, RunsPersistenceError> {
    let result = database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!("{sql} WHERE {MATCH_ATTEMPT}"),
            values,
        ))
        .await?;
    Ok(result.rows_affected() == 1)
}

#[cfg(test)]
#[path = "thread_settlement_tests.rs"]
mod tests;

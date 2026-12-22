//! Shared transaction write used whenever a closed chat reopens.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};

use super::thread_settlement::{ThreadSettlement, MATCH_ATTEMPT};
use super::{chat_run_close::append_chat_activity_frame, RunsPersistenceError, RunsServices};

/// The condition that authorizes clearing the current close.
pub enum ReopenChatCondition<'a> {
    /// The activity timestamp is strictly newer than the stored close.
    AfterClose,
    /// The attempt that read a newer activity still owns the observed close.
    Settlement(&'a ThreadSettlement),
    /// The observed close timestamp still matches.
    ClosedAt(&'a str),
}

/// Clears a current close and its settlement debt in the caller's transaction.
/// A stale or repeated request leaves the run and journal alone.
pub async fn reopen_chat_run_in(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
    reopened_at: &str,
    condition: ReopenChatCondition<'_>,
) -> Result<bool, RunsPersistenceError> {
    let mut values = vec![reopened_at.into(), agent_run_id.into()];
    let condition = match condition {
        ReopenChatCondition::AfterClose => {
            values.push(reopened_at.into());
            "julianday(?) > julianday(closed_at)".to_owned()
        }
        ReopenChatCondition::Settlement(settlement) => {
            if settlement.agent_run_id != agent_run_id {
                return Ok(false);
            }
            values.push(reopened_at.into());
            values.extend(settlement.match_values());
            format!(
                "julianday(?) > julianday(closed_at) AND EXISTS (
                SELECT 1 FROM t3_thread_settle_journal WHERE {MATCH_ATTEMPT})"
            )
        }
        ReopenChatCondition::ClosedAt(closed_at) => {
            values.push(closed_at.into());
            "closed_at = ?".to_owned()
        }
    };
    let result = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "UPDATE agent_runs SET closed_at = NULL, closed_by = NULL, reopened_at = ?
                     WHERE id = ? AND closed_at IS NOT NULL AND {condition}"
            ),
            values,
        ))
        .await?;
    if result.rows_affected() != 1 {
        return Ok(false);
    }
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "DELETE FROM t3_thread_settle_journal WHERE agent_run_id = ?",
            [agent_run_id.into()],
        ))
        .await?;
    Ok(true)
}

/// Reopens the observed close and publishes its new holding atomically.
pub async fn record_chat_reopen_in(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    agent_run_id: &str,
    issue_id: &str,
    closed_at: &str,
    reopened_at: &str,
) -> Result<bool, RunsPersistenceError> {
    let opened = reopen_chat_run_in(
        transaction,
        agent_run_id,
        reopened_at,
        ReopenChatCondition::ClosedAt(closed_at),
    )
    .await?;
    if opened {
        append_chat_activity_frame(
            transaction,
            runs,
            agent_run_id,
            issue_id,
            reopened_at,
            "outside_activity",
        )
        .await?;
    }
    Ok(opened)
}

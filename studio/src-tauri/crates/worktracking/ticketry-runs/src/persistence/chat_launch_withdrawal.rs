//! What a chat run's end withdraws, inside the end transaction: a launch
//! nobody is sending and follow-ups T3 has not answered.
//!
//! A `prepared` launch, or one whose lease expired, moves to
//! `cleanup_pending`, so recovery never sends it and instead interrupts
//! whatever an earlier attempt may have started. A `prepared` effect is not
//! proof that nothing was sent: a deferred retry returns to `prepared`. A
//! launch under a live lease is being sent right now; its sender owns it and
//! checks the end itself. Pending `dispatch_message` commands are refused;
//! the launch command stays with its effect, and interrupts are the cleanup.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};

use super::error::RunsPersistenceError;
use super::timestamp::database_now;

const ENDED_CODE: &str = "chat_launch_ended";
const ENDED_MESSAGE: &str = "The chat run ended before its launch was confirmed.";

pub(crate) async fn withdraw_unsent_in(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    let now = database_now();
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE runs_launch_effects
             SET state = 'cleanup_pending', lease_owner = NULL, lease_expires_at = NULL,
                 last_error_code = ?, last_error_message = ?, updated_at = ?
             WHERE agent_run_id = ? AND host = 't3_thread' AND automation_attempt_id IS NULL
               AND (state = 'prepared' OR (state = 'leased' AND lease_expires_at < ?))",
            [
                ENDED_CODE.into(),
                ENDED_MESSAGE.into(),
                now.clone().into(),
                agent_run_id.into(),
                now.clone().into(),
            ],
        ))
        .await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE t3_thread_commands
             SET state = 'rejected', error = 'The chat run ended.', settled_at = ?
             WHERE agent_run_id = ? AND state = 'pending' AND kind = 'dispatch_message'",
            [now.into(), agent_run_id.into()],
        ))
        .await?;
    Ok(())
}

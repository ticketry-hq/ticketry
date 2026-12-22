//! One transaction that ends a chat run and stops any launch still in flight
//! for it, without taking a launch another task holds leased.
//!
//! It records the terminal fact, refuses every pending launch step and
//! follow-up with `run_ended`, records the chat cleanup row (which withdraws
//! a Conversation's unsent launch), and settles a ticket launch through
//! `launch_end_settlement`. No T3 call is made: the chat host's cleanup drain
//! interrupts whatever T3 already accepted. An ended run is left as it is,
//! except that a caller naming its own live launch lease (a sender that
//! found the end at a fence) settles that launch `run_ended_before_launch`
//! without touching the run's outcome.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement,
    TransactionTrait,
};

use super::launch_end_settlement::{settle_for_ended_run_in, EndedLaunch};
use super::{
    record_chat_cleanup_in, timestamp, EndOfLifeOrigin, RunsPersistenceError,
    RunsPersistenceErrorCode, RunsServices, TerminalFact, TerminalOutcome,
};

/// What [`end_chat_run`] did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChatRunEnd {
    /// The run had already ended; nothing was written.
    pub already_ended: bool,
    pub launch: EndedLaunch,
}

/// Ends a chat run. `lease_owner` names the caller's own launch lease, which
/// the end may settle; a live lease held by anyone else is left to its holder.
pub async fn end_chat_run(
    database: &DatabaseConnection,
    agent_run_id: &str,
    origin: EndOfLifeOrigin,
    lease_owner: Option<&str>,
) -> Result<ChatRunEnd, RunsPersistenceError> {
    let runs = RunsServices::new(database.clone());
    let transaction = database.begin().await?;
    let ended = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT ended_at IS NOT NULL AS ended FROM agent_runs WHERE id = ?",
            [agent_run_id.into()],
        ))
        .await?
        .ok_or_else(|| {
            RunsPersistenceError::new(RunsPersistenceErrorCode::NotFound, "Unknown Agent Run.")
        })?
        .try_get::<bool>("", "ended")?;
    if ended {
        let launch = match lease_owner {
            Some(owner) => {
                settle_for_ended_run_in(
                    &transaction,
                    runs.lifecycle().events(),
                    agent_run_id,
                    Some(owner),
                )
                .await?
            }
            None => EndedLaunch::None,
        };
        transaction.commit().await?;
        return Ok(ChatRunEnd {
            already_ended: true,
            launch,
        });
    }
    let (applied, launch) =
        end_live_in(&transaction, &runs, agent_run_id, origin, lease_owner).await?;
    transaction.commit().await?;
    if applied {
        runs.lifecycle().events().wake_committed();
    }
    Ok(ChatRunEnd {
        already_ended: false,
        launch,
    })
}

/// Ends a live chat run inside `transaction`: the terminal fact, pending
/// launch steps refused, the chat cleanup row and the launch settlement.
/// Returns whether the terminal fact applied (so the caller wakes the event
/// stream after its commit) and how the launch settled. A close of a live
/// chat (`chat_run_close`) ends it through here too.
pub(super) async fn end_live_in(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    agent_run_id: &str,
    origin: EndOfLifeOrigin,
    lease_owner: Option<&str>,
) -> Result<(bool, EndedLaunch), RunsPersistenceError> {
    let acceptance = runs
        .lifecycle()
        .apply_terminal_fact_in_attributed(
            transaction,
            TerminalFact {
                agent_run_id: agent_run_id.to_owned(),
                outcome: TerminalOutcome::Terminated,
                occurred_at: chrono::Utc::now().to_rfc3339(),
                exit_code: None,
            },
            origin,
        )
        .await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE t3_thread_commands
             SET state = 'rejected', error = 'run_ended', settled_at = ?
             WHERE agent_run_id = ? AND state = 'pending'
               AND (launch_step > 0 OR kind = 'dispatch_message')",
            [timestamp::database_now().into(), agent_run_id.into()],
        ))
        .await?;
    record_chat_cleanup_in(transaction, agent_run_id).await?;
    let launch = settle_for_ended_run_in(
        transaction,
        runs.lifecycle().events(),
        agent_run_id,
        lease_owner,
    )
    .await?;
    Ok((acceptance.applied, launch))
}

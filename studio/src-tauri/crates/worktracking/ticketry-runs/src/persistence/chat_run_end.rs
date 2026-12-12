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

use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};

use serde_json::json;

use super::launch_end_settlement::{settle_for_ended_run_in, EndedLaunch};
use super::write_transaction::begin_write;
use super::{
    record_chat_cleanup_in, run_holding_in, timestamp, work_item_scope, EndOfLifeOrigin,
    NewStatusEvent, RunsPersistenceError, RunsPersistenceErrorCode, RunsServices, TerminalFact,
    TerminalOutcome,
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
    let transaction = begin_write(database).await?;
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

/// Closes a chat run: ends it as [`end_chat_run`] does with a person stop
/// when it is still live, then sets `closed_at`, all in one transaction. A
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
    let transaction = begin_write(database).await?;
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
            "UPDATE agent_runs SET closed_at = ? WHERE id = ?",
            [closed_at.clone().into(), agent_run_id.into()],
        ))
        .await?;
    append_closed_frame(&transaction, &runs, agent_run_id, &issue_id, &closed_at).await?;
    transaction.commit().await?;
    runs.lifecycle().events().wake_committed();
    Ok(())
}

/// Appends the close's `agent_run.terminal_activity` frame with the run's
/// holding as it stands after the mark. A run whose work item is gone has no
/// project to stream to and appends nothing.
async fn append_closed_frame(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    agent_run_id: &str,
    issue_id: &str,
    closed_at: &str,
) -> Result<(), RunsPersistenceError> {
    let Some(project_id) = work_item_scope::project_id(transaction, issue_id).await? else {
        return Ok(());
    };
    let holding = run_holding_in(transaction, agent_run_id, closed_at).await?;
    let payload = json!({"type": "closed", "at": closed_at, "run": holding});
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

/// Ends a live chat run inside `transaction`: the terminal fact, pending
/// launch steps refused, the chat cleanup row and the launch settlement.
/// Returns whether the terminal fact applied (so the caller wakes the event
/// stream after its commit) and how the launch settled.
async fn end_live_in(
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
    reject_pending_chat_steps_in(transaction, agent_run_id).await?;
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

pub(crate) async fn reject_pending_chat_steps_in(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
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
    Ok(())
}

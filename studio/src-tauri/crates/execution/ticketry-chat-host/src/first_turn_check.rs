//! The first-turn check for a ticket chat (D-5, D-6).
//!
//! A ticket chat's run counts as having reached Ticketry only once its first
//! authenticated MCP handshake is recorded (`mcp_handshake_at`), and the
//! bridge reports the folder the provider started it in
//! (`mcp_handshake_cwd`). When the thread's first T3 run has ended, the
//! watcher asks [`check_first_turn`]:
//!
//! - no handshake: the run stays live, says `ticketry_mcp_unreached` and is
//!   marked pending (`t3_first_turn_pending_at`);
//! - a handshake from another folder than the run's worktree: the run ends
//!   and records `chat_folder_mismatch`;
//! - otherwise nothing changes.
//!
//! While the marker is set the watcher asks again on every poll, so the
//! check does not depend on the reason surviving: a later lifecycle change
//! clears the reason and the next check sets it again; a late handshake
//! from the worktree clears it (with its event), and one from another folder
//! ends the run. Either outcome clears the marker.
//!
//! Both folders are resolved before comparing, so a symlinked prefix (macOS
//! `/var` and `/private/var`) is not a mismatch. Every write is idempotent.
//! A crash between the cursor commit that passes the first run and the first
//! check skips the check for that run, and the launch's own snapshot check
//! (`settle_present`) still guarded the thread's worktree.

use std::path::Path;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};
use ticketry_runs::{end_chat_run, EndOfLifeOrigin, RunsPersistenceError, RunsServices};

#[path = "first_turn_event.rs"]
mod first_turn_event;

pub(crate) const UNREACHED_REASON: &str = "ticketry_mcp_unreached";
pub(crate) const FOLDER_MISMATCH: &str = "chat_folder_mismatch";

/// What the first turn showed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FirstTurn {
    /// The bridge reached Ticketry from the run's worktree (or the run has
    /// no worktree to compare with).
    Reached,
    /// No authenticated handshake: the agent never reached Ticketry.
    NotReached,
    /// The bridge ran in another folder; the run has been ended.
    WrongFolder,
}

/// Checks `agent_run_id`'s first turn and applies its outcome. An unknown
/// or already ended run is left alone and answers `Reached`.
pub(crate) async fn check_first_turn(
    runs: &RunsServices,
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<FirstTurn, RunsPersistenceError> {
    let Some(row) = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT mcp_handshake_at, mcp_handshake_cwd, cwd, ended_at, attention_reason,
                    t3_first_turn_pending_at IS NOT NULL AS pending
             FROM agent_runs WHERE id = ?",
            [agent_run_id.into()],
        ))
        .await?
    else {
        return Ok(FirstTurn::Reached);
    };
    if row.try_get::<Option<String>>("", "ended_at")?.is_some() {
        return Ok(FirstTurn::Reached);
    }
    let handshake: Option<String> = row.try_get("", "mcp_handshake_at")?;
    let bridge: Option<String> = row.try_get("", "mcp_handshake_cwd")?;
    let worktree: Option<String> = row.try_get("", "cwd")?;
    let marked = row
        .try_get::<Option<String>>("", "attention_reason")?
        .as_deref()
        == Some(UNREACHED_REASON);
    let pending: bool = row.try_get("", "pending")?;
    let outcome = first_turn(handshake.as_deref(), bridge.as_deref(), worktree.as_deref());
    match outcome {
        FirstTurn::Reached if pending || marked => {
            settle_reached(runs, database, agent_run_id).await?
        }
        FirstTurn::Reached => {}
        FirstTurn::NotReached if pending && marked => {}
        FirstTurn::NotReached => mark_unreached(runs, database, agent_run_id).await?,
        FirstTurn::WrongFolder => end_wrong_folder(database, agent_run_id).await?,
    }
    Ok(outcome)
}

/// The outcome for the recorded facts, without writing.
pub(crate) fn first_turn(
    handshake_at: Option<&str>,
    bridge_folder: Option<&str>,
    worktree: Option<&str>,
) -> FirstTurn {
    if handshake_at.is_none() {
        return FirstTurn::NotReached;
    }
    match (bridge_folder, worktree) {
        (Some(bridge), Some(worktree)) if resolved(bridge) != resolved(worktree) => {
            FirstTurn::WrongFolder
        }
        _ => FirstTurn::Reached,
    }
}

fn resolved(folder: &str) -> std::path::PathBuf {
    let path = Path::new(folder);
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The run stays live (Phase 2 D-9): it is marked pending and says why it
/// needs a look, in the run's `agent_run.lifecycle` event so a status
/// listener sees it. The reason is written only over no reason and only
/// while no handshake is recorded, so a handshake that lands after the read
/// is never marked unreached; the marker is written regardless, so the next
/// poll checks again.
async fn mark_unreached(
    runs: &RunsServices,
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    let transaction = database.begin().await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET t3_first_turn_pending_at = ?
             WHERE id = ? AND ended_at IS NULL AND t3_first_turn_pending_at IS NULL",
            [chrono::Utc::now().to_rfc3339().into(), agent_run_id.into()],
        ))
        .await?;
    let marked = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET attention_reason = ?
             WHERE id = ? AND ended_at IS NULL AND mcp_handshake_at IS NULL
               AND attention_reason IS NULL",
            [UNREACHED_REASON.into(), agent_run_id.into()],
        ))
        .await?;
    let appended = marked.rows_affected() == 1
        && first_turn_event::append(runs, &transaction, agent_run_id, Some(UNREACHED_REASON))
            .await?;
    transaction.commit().await?;
    if appended {
        runs.lifecycle().events().wake_committed();
    }
    Ok(())
}

/// A handshake from the worktree: the marker clears, and so does the
/// unreached reason if it is still the run's reason, with its event.
async fn settle_reached(
    runs: &RunsServices,
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    let transaction = database.begin().await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET t3_first_turn_pending_at = NULL WHERE id = ?",
            [agent_run_id.into()],
        ))
        .await?;
    let cleared = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET attention_reason = NULL
             WHERE id = ? AND ended_at IS NULL AND attention_reason = ?",
            [agent_run_id.into(), UNREACHED_REASON.into()],
        ))
        .await?;
    let appended = cleared.rows_affected() == 1
        && first_turn_event::append(runs, &transaction, agent_run_id, None).await?;
    transaction.commit().await?;
    if appended {
        runs.lifecycle().events().wake_committed();
    }
    Ok(())
}

/// Records the reason and clears the marker, then ends the run as an
/// unattributed host decision; the run's cleanup interrupts the thread.
async fn end_wrong_folder(
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET error = ?, t3_first_turn_pending_at = NULL
             WHERE id = ? AND ended_at IS NULL",
            [FOLDER_MISMATCH.into(), agent_run_id.into()],
        ))
        .await?;
    end_chat_run(database, agent_run_id, EndOfLifeOrigin::Unattributed, None).await?;
    Ok(())
}

#[cfg(test)]
#[path = "first_turn_check_tests.rs"]
mod tests;

//! The first-turn check for a ticket chat (D-5, D-6).
//!
//! A ticket chat's run counts as having reached Ticketry only once its first
//! authenticated MCP handshake is recorded (`mcp_handshake_at`), and the
//! bridge reports the folder the provider started it in
//! (`mcp_handshake_cwd`). When the thread's first T3 run has ended, the
//! watcher asks [`check_first_turn`]:
//!
//! - no handshake: the run stays live and says `ticketry_mcp_unreached`;
//! - a handshake from another folder than the run's worktree: the run ends
//!   and records `chat_folder_mismatch`;
//! - otherwise nothing changes.
//!
//! Both folders are resolved before comparing, so a symlinked prefix (macOS
//! `/var` and `/private/var`) is not a mismatch. Every write is idempotent:
//! the watcher calls this once, after the cursor that passes the first run
//! commits; a crash between that commit and this call skips the check for
//! that run, and the launch's own snapshot check (`settle_present`) still
//! guarded the thread's worktree.

use std::path::Path;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};
use serde_json::json;
use ticketry_runs::{
    end_chat_run, run_holding_in, EndOfLifeOrigin, NewStatusEvent, RunsPersistenceError,
    RunsServices,
};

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
            "SELECT mcp_handshake_at, mcp_handshake_cwd, cwd, ended_at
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
    let outcome = first_turn(handshake.as_deref(), bridge.as_deref(), worktree.as_deref());
    match outcome {
        FirstTurn::Reached => {}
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

/// The run stays live (Phase 2 D-9); it only says why it needs a look, in
/// the run's `agent_run.lifecycle` event so a status listener sees it. The
/// next lifecycle change replaces the reason, as any attention reason. A run
/// already marked writes nothing.
async fn mark_unreached(
    runs: &RunsServices,
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    let transaction = database.begin().await?;
    let marked = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET attention_reason = ?
             WHERE id = ? AND ended_at IS NULL AND attention_reason IS NOT ?",
            [
                UNREACHED_REASON.into(),
                agent_run_id.into(),
                UNREACHED_REASON.into(),
            ],
        ))
        .await?;
    if marked.rows_affected() == 0 {
        return Ok(());
    }
    let Some(row) = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT r.lifecycle_state, r.launch_state, r.launch_model, r.issue_id, i.project_id
             FROM agent_runs r JOIN worktracker_issue i ON i.id = r.issue_id
             WHERE r.id = ?",
            [agent_run_id.into()],
        ))
        .await?
    else {
        transaction.commit().await?;
        return Ok(());
    };
    let state: Option<String> = row.try_get("", "lifecycle_state")?;
    let state = state.unwrap_or_else(|| "unknown".to_owned());
    let issue_id: String = row.try_get("", "issue_id")?;
    let project_id: String = row.try_get("", "project_id")?;
    let now = chrono::Utc::now().to_rfc3339();
    let holding = run_holding_in(&transaction, agent_run_id, &now).await?;
    let effective_state = holding
        .as_ref()
        .map(|holding| holding.effective_state.clone())
        .unwrap_or_else(|| state.clone());
    let payload = json!({
        "agentRunId": agent_run_id,
        "state": state,
        "effectiveState": effective_state,
        "occurredAt": now,
        "providerSessionCaptured": false,
        "run": holding,
        "launchState": row.try_get::<Option<String>>("", "launch_state")?,
        "launchModel": row.try_get::<Option<String>>("", "launch_model")?,
        "attentionReason": UNREACHED_REASON,
    });
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    runs.lifecycle()
        .events()
        .append(
            &transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id: &project_id,
                event_kind: "agent_run.lifecycle",
                payload_version: 1,
                subject_kind: "agent_run",
                subject_id: agent_run_id,
                agent_run_id: Some(agent_run_id),
                automation_attempt_id: None,
                work_item_id: Some(&issue_id),
                payload: &payload,
            },
        )
        .await?;
    transaction.commit().await?;
    runs.lifecycle().events().wake_committed();
    Ok(())
}

/// Records the reason, then ends the run as an unattributed host decision;
/// the run's cleanup interrupts the thread.
async fn end_wrong_folder(
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET error = ? WHERE id = ? AND ended_at IS NULL",
            [FOLDER_MISMATCH.into(), agent_run_id.into()],
        ))
        .await?;
    end_chat_run(database, agent_run_id, EndOfLifeOrigin::Unattributed, None).await?;
    Ok(())
}

#[cfg(test)]
#[path = "first_turn_check_tests.rs"]
mod tests;

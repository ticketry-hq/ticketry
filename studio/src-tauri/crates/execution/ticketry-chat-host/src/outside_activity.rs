//! Activity on an ended chat: a turn the person started in T3 (phone or web)
//! after Ticketry ended the run sets `t3_outside_activity_at`. When that turn
//! was requested after the chat was closed, the same write clears
//! `closed_at`, so the chat comes back to the Conversations list as an
//! ordinary ended chat, closable again (CDN-3622). A turn from before the
//! close, seen only by a later poll, marks the chat but leaves it closed.
//!
//! The watch cursor is the watermark. Each poll moves it past every turn it
//! has seen, so a mark the person acknowledged is never set again by the same
//! turn; acknowledging clears only the mark, never the cursor. A turn that
//! carries a message Ticketry journaled (its launch or a follow-up) is
//! Ticketry's own, however late T3 ran it, and never marks the chat.

use chrono::{DateTime, Utc};
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement,
    TransactionTrait,
};
use serde_json::json;
use ticketry_runs::{
    reopen_chat_run_in, run_holding_in, NewStatusEvent, ReopenChatCondition, RunsPersistenceError,
    RunsServices, ThreadSettlement,
};

use crate::lifecycle_mapping::{parse, stored_time, WatchCursor};
use crate::t3_watch_store::{save_cursor, WatchedRun};
use crate::thread_snapshot::ThreadSnapshot;

/// The latest turn requested after the run ended, not seen before and not
/// carrying one of Ticketry's `journaled` messages, and the cursor past every
/// turn in `snapshot`.
pub(crate) fn outside_turn(
    run: &WatchedRun,
    snapshot: &ThreadSnapshot,
    journaled: &[String],
) -> (Option<String>, WatchCursor) {
    if run.cursor.sequence == Some(snapshot.sequence) {
        return (None, run.cursor);
    }
    let ended = run.ended_at.as_deref().and_then(stored_time);
    let mut latest: Option<(DateTime<Utc>, String)> = None;
    let mut ordinal = run.cursor.ordinal;
    for turn in &snapshot.projection.runs {
        ordinal = ordinal.max(turn.ordinal + 1);
        if turn.ordinal < run.cursor.ordinal
            || turn
                .user_message_id
                .as_ref()
                .is_some_and(|id| journaled.contains(id))
        {
            continue;
        }
        let Some(text) = turn.requested_at.as_deref() else {
            continue;
        };
        let Some(at) = parse(text) else { continue };
        if ended.is_some_and(|ended| at > ended)
            && latest.as_ref().is_none_or(|(seen, _)| at > *seen)
        {
            latest = Some((at, text.to_owned()));
        }
    }
    let cursor = WatchCursor {
        ordinal,
        sequence: Some(snapshot.sequence),
        started: run.cursor.started,
    };
    (latest.map(|(_, text)| text), cursor)
}

/// Stores the cursor and any outside activity within the ended watcher's
/// transaction, after the watcher verifies that the observed row still matches.
pub(crate) async fn record_in(
    runs: &RunsServices,
    transaction: &DatabaseTransaction,
    run: &WatchedRun,
    at: Option<&str>,
    cursor: &WatchCursor,
) -> Result<bool, RunsPersistenceError> {
    let Some(at) = at else {
        if *cursor != run.cursor {
            save_cursor(transaction, &run.id, cursor).await?;
        }
        return Ok(false);
    };
    reopen_chat_run_in(transaction, &run.id, at, ReopenChatCondition::AfterClose).await?;
    mark_in(runs, transaction, run, at, cursor).await?;
    Ok(true)
}

/// Applies outside activity only to the close generation the drain read.
pub(crate) async fn record_for_close(
    runs: &RunsServices,
    database: &DatabaseConnection,
    run: &WatchedRun,
    at: &str,
    cursor: &WatchCursor,
    close: &ThreadSettlement,
) -> Result<bool, RunsPersistenceError> {
    let transaction = database.begin().await?;
    if !reopen_chat_run_in(
        &transaction,
        &run.id,
        at,
        ReopenChatCondition::Settlement(close),
    )
    .await?
    {
        return Ok(false);
    }
    mark_in(runs, &transaction, run, at, cursor).await?;
    transaction.commit().await?;
    runs.lifecycle().events().wake_committed();
    Ok(true)
}

async fn mark_in(
    runs: &RunsServices,
    transaction: &DatabaseTransaction,
    run: &WatchedRun,
    at: &str,
    cursor: &WatchCursor,
) -> Result<(), RunsPersistenceError> {
    save_cursor(transaction, &run.id, cursor).await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET t3_outside_activity_at = ? WHERE id = ?",
            [at.into(), run.id.clone().into()],
        ))
        .await?;
    append_activity_frame(runs, transaction, run, at).await
}

/// Publishes the current holding, also used for a T3 unsettle unaccompanied
/// by an outside turn.
pub(crate) async fn append_activity_frame(
    runs: &RunsServices,
    transaction: &DatabaseTransaction,
    run: &WatchedRun,
    at: &str,
) -> Result<(), RunsPersistenceError> {
    let holding = run_holding_in(transaction, &run.id, at).await?;
    let payload = json!({"type": "outside_activity", "at": at, "run": holding});
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    runs.lifecycle()
        .events()
        .append(
            transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id: &run.project_id,
                event_kind: "agent_run.terminal_activity",
                payload_version: 1,
                subject_kind: "agent_run",
                subject_id: &run.id,
                agent_run_id: Some(&run.id),
                automation_attempt_id: None,
                work_item_id: Some(&run.issue_id),
                payload: &payload,
            },
        )
        .await?;
    Ok(())
}

//! Reflect an ended chat's outside activity and T3 settlement together.

use sea_orm::{SqliteTransactionMode, TransactionOptions, TransactionTrait};
use ticketry_runs::{
    record_confirmed_chat_settlement_in, reopen_chat_run_in, ReopenChatCondition,
    RunsPersistenceError,
};

use crate::command_journal::CommandJournal;
use crate::launch_service::ChatRunHost;
use crate::outside_activity::{append_activity_frame, outside_turn, record_in};
use crate::t3_watch_store::{ended_run, WatchedRun};
use crate::thread_snapshot::{ThreadClosure, ThreadSnapshot};

pub(crate) async fn observe_ended_chat(
    host: &ChatRunHost,
    environment_id: &str,
    observed: &WatchedRun,
    snapshot: &ThreadSnapshot,
) -> Result<bool, RunsPersistenceError> {
    let thread = &snapshot.projection.thread;
    if thread.closure() != ThreadClosure::Open {
        return Ok(false);
    }

    // Take the write lock after the T3 read. Comparing the full observation
    // protects the close generation, lifecycle, and cursor from stale polls.
    let transaction = host
        .database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await?;
    if ended_run(&transaction, environment_id, &observed.id)
        .await?
        .as_ref()
        != Some(observed)
    {
        transaction.rollback().await?;
        return Ok(false);
    }

    let journaled = CommandJournal::journaled_message_ids(&transaction, &observed.id).await?;
    let (at, cursor) = outside_turn(observed, snapshot, &journaled);
    let marked = record_in(&host.runs, &transaction, observed, at.as_deref(), &cursor).await?;
    let current = if marked {
        ended_run(&transaction, environment_id, &observed.id).await?
    } else {
        Some(observed.clone())
    };

    let mut reflected = false;
    // The activity frame already reopened this generation when a turn arrived
    // after its close. Do not interpret that same snapshot as another change.
    if let Some(run) = current.filter(|row| row.closed_at == observed.closed_at) {
        match (
            run.closed_at.as_deref(),
            run.settlement_state.as_deref(),
            thread.is_settled(),
        ) {
            (_, None, true) => {
                record_confirmed_chat_settlement_in(
                    &transaction,
                    &host.runs,
                    &run.id,
                    &run.issue_id,
                    thread.settled_at.as_deref(),
                )
                .await?;
                reflected = true;
            }
            (Some(closed_at), Some("settled"), false) => {
                let at = thread
                    .unsettled_at
                    .as_deref()
                    .and_then(|at| ticketry_runs::normalize_timestamp(at).ok())
                    .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
                if reopen_chat_run_in(
                    &transaction,
                    &run.id,
                    &at,
                    ReopenChatCondition::ClosedAt(closed_at),
                )
                .await?
                {
                    append_activity_frame(&host.runs, &transaction, &run, &at).await?;
                    reflected = true;
                }
            }
            // The drain confirms the parent and its direct side chats before
            // marking an owed or failed settlement as confirmed.
            _ => {}
        }
    }
    transaction.commit().await?;
    if marked || reflected {
        host.runs.lifecycle().events().wake_committed();
    }
    Ok(marked)
}

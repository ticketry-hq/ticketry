//! Pays a Ticketry close's outstanding thread settlement against the run's
//! own Ready environment, including its direct T3 side chats.

use chrono::Utc;
use ticketry_runs::{
    complete_thread_settlement, due_thread_settlements, refuse_thread_settlement,
    remove_thread_settlement, thread_settlement_is_current, RunsPersistenceError, ThreadSettlement,
};

use crate::chat_close_turn::take_turn;
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::child_threads::side_chats;
use crate::command_journal::{digest, CommandJournal};
use crate::launch_service::ChatRunHost;
use crate::lifecycle_mapping::{parse, stored_time};
use crate::orchestration_commands::settle_thread;
use crate::outside_activity::{outside_turn, record_for_close};
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_cleanup::stop_one_thread;
use crate::run_threads::launch_unsettled;
use crate::t3_watch_store::ended_run;
use crate::thread_snapshot::{fetch_snapshot, SnapshotRead, ThreadClosure, ThreadSnapshot};

const MAX_REFUSALS: i64 = 12;

pub(crate) async fn drain(host: &ChatRunHost, endpoint: &SupervisedEndpoint) {
    let rows = match due_thread_settlements(&host.database, endpoint.environment_id()).await {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("[chat-host] thread settle scan: {error}");
            return;
        }
    };
    for row in rows {
        if let Err(error) = pay_close(host, endpoint, &row).await {
            eprintln!("[chat-host] thread settle {}: {error}", row.agent_run_id);
        }
    }
}

async fn pay_close(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    row: &ThreadSettlement,
) -> Result<(), RunsPersistenceError> {
    let _turn = take_turn(&row.agent_run_id).await;
    if !thread_settlement_is_current(&host.database, row).await?
        || launch_unsettled(&host.database, &row.agent_run_id).await?
        || parent_to_settle(host, endpoint, row).await?.is_none()
    {
        return Ok(());
    }
    let Ok(connection) = host.access.open_connection(endpoint).await else {
        return Ok(());
    };
    let Ok(children) = side_chats(&connection, &row.thread_id).await else {
        return Ok(());
    };

    // Request interrupts for all active side chats before attempting any
    // settlement. One child that stays busy cannot delay stopping the rest.
    if !row.failed {
        let mut idle = true;
        for child in &children {
            if parent_to_settle(host, endpoint, row).await?.is_none() {
                return Ok(());
            }
            match read(endpoint, child).await {
                SnapshotRead::Present(snapshot)
                    if snapshot.projection.thread.closure() == ThreadClosure::Open
                        && !snapshot.projection.thread.is_settled() =>
                {
                    idle &= stop_one_thread(host, endpoint, &row.agent_run_id, child).await
                        == Some(true);
                }
                SnapshotRead::Unreachable => idle = false,
                _ => {}
            }
        }
        if !idle {
            return Ok(());
        }
    }

    // Existing End cleanup still gates every settlement command. A side
    // chat's interrupt can be sent while End is waiting on the parent.
    if row.cleanup_pending {
        return Ok(());
    }
    for child in &children {
        if !settle_target(host, endpoint, &connection, row, child).await? {
            return Ok(());
        }
    }
    // The family may have changed while a side chat was stopping.
    if side_chats(&connection, &row.thread_id).await.ok().as_ref() != Some(&children) {
        return Ok(());
    }
    if settle_target(host, endpoint, &connection, row, &row.thread_id).await?
        && parent_to_settle(host, endpoint, row)
            .await?
            .is_some_and(|parent| parent.projection.thread.is_settled())
        && side_chats(&connection, &row.thread_id).await.ok().as_ref() == Some(&children)
    {
        complete_thread_settlement(&host.database, row).await?;
    }
    Ok(())
}

async fn settle_target(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    connection: &RpcConnection,
    row: &ThreadSettlement,
    target: &str,
) -> Result<bool, RunsPersistenceError> {
    let side_snapshot = if target == row.thread_id {
        None
    } else {
        Some(read(endpoint, target).await)
    };
    let Some(parent) = parent_to_settle(host, endpoint, row).await? else {
        return Ok(false);
    };
    let snapshot = match side_snapshot {
        None => parent,
        Some(SnapshotRead::Present(snapshot))
            if snapshot.projection.thread.closure() == ThreadClosure::Open =>
        {
            snapshot
        }
        Some(SnapshotRead::Unreachable) => return Ok(false),
        _ => return Ok(true),
    };
    if snapshot.projection.thread.is_settled() {
        return Ok(true);
    }
    if row.failed {
        return Ok(false);
    }
    let latest_run_id = snapshot
        .projection
        .runs
        .iter()
        .max_by_key(|run| run.ordinal)
        .map(|run| run.id.as_str())
        .filter(|id| !id.is_empty());
    let key = digest(&[&row.generation, target, &row.attempts.to_string()]);
    let command = settle_thread(&format!("ticketry-settle-{key}"), target, latest_run_id);
    match connection.call(command.tag, command.payload).await {
        Ok(_) => Ok(match read(endpoint, target).await {
            SnapshotRead::Present(after)
                if after.projection.thread.closure() == ThreadClosure::Open =>
            {
                after.projection.thread.is_settled()
            }
            SnapshotRead::Unreachable => false,
            _ => target != row.thread_id,
        }),
        Err(RpcError::Rejected { message, .. }) => {
            let next_attempt_at = retry_at(row.attempts);
            let recorded =
                refuse_thread_settlement(&host.database, row, next_attempt_at.as_deref()).await?;
            if recorded && next_attempt_at.is_none() {
                eprintln!(
                    "[chat-host] thread settle {} gave up on {target}: {message}",
                    row.agent_run_id
                );
            }
            Ok(false)
        }
        Err(_) => Ok(false),
    }
}

fn retry_at(attempts: i64) -> Option<String> {
    if attempts + 1 >= MAX_REFUSALS {
        return None;
    }
    let minutes = (1_i64 << attempts).min(60);
    Some((Utc::now() + chrono::Duration::minutes(minutes)).to_rfc3339())
}

/// Reads the parent, handles a later T3 turn, and checks that this is still
/// the close generation we are paying before a command can be sent.
async fn parent_to_settle(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    row: &ThreadSettlement,
) -> Result<Option<ThreadSnapshot>, RunsPersistenceError> {
    let database = &host.database;
    let reading = read(endpoint, &row.thread_id).await;
    if host
        .ready_endpoint()
        .ok()
        .is_none_or(|current| !std::ptr::eq(current.as_ref(), endpoint))
        || !thread_settlement_is_current(database, row).await?
    {
        return Ok(None);
    }
    let snapshot = match reading {
        SnapshotRead::Present(snapshot)
            if snapshot.projection.thread.closure() == ThreadClosure::Open =>
        {
            snapshot
        }
        SnapshotRead::Unreachable => return Ok(None),
        _ => {
            remove_thread_settlement(database, row).await?;
            return Ok(None);
        }
    };
    let Some(closed) = stored_time(&row.closed_at) else {
        return Ok(None);
    };
    let has_later_turn = snapshot.projection.runs.iter().any(|run| {
        run.requested_at
            .as_deref()
            .and_then(parse)
            .is_some_and(|at| at > closed)
    });
    if has_later_turn {
        let Some(run) = ended_run(database, endpoint.environment_id(), &row.agent_run_id).await?
        else {
            return Ok(None);
        };
        let journaled = CommandJournal::journaled_message_ids(database, &run.id).await?;
        let (at, cursor) = outside_turn(&run, &snapshot, &journaled);
        if let Some(at) = at
            .as_deref()
            .filter(|at| parse(at).is_some_and(|at| at > closed))
        {
            record_for_close(&host.runs, database, &run, at, &cursor, row).await?;
            return Ok(None);
        }
        if !thread_settlement_is_current(database, row).await? {
            return Ok(None);
        }
    }
    Ok(Some(snapshot))
}

async fn read(endpoint: &SupervisedEndpoint, thread_id: &str) -> SnapshotRead {
    fetch_snapshot(endpoint.origin(), &endpoint.bearer_token(), thread_id).await
}

#[cfg(test)]
#[path = "thread_settle_drain_tests.rs"]
mod tests;

//! Unsettle a closed run's thread and reopen only the close that was read.

use std::{sync::Arc, time::Duration};

use sea_orm::{
    ConnectionTrait, DbBackend, FromQueryResult, SqliteTransactionMode, Statement,
    TransactionOptions, TransactionTrait,
};
use ticketry_launch::RunReopenError;
use ticketry_runs::record_chat_reopen_in;

use crate::chat_close_turn::take_turn;
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::digest;
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::unsettle_thread;
use crate::rpc_connection::RpcError;
use crate::thread_snapshot::{fetch_snapshot, SnapshotRead, ThreadClosure, ThreadSnapshot};

const READ_BACK_LIMIT: Duration = Duration::from_secs(2);
const READ_BACK_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Eq, FromQueryResult, PartialEq)]
struct ClosedChat {
    issue_id: String,
    closed_at: String,
    ended_at: Option<String>,
    reopened_at: Option<String>,
    thread_id: Option<String>,
    environment_id: Option<String>,
    generation: Option<String>,
}

async fn closed_chat(
    database: &impl ConnectionTrait,
    run_id: &str,
) -> Result<Option<ClosedChat>, RunReopenError> {
    // One read captures the run and its journal generation together, including
    // older closures that have no journal row.
    ClosedChat::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT r.issue_id, r.closed_at, r.ended_at, r.reopened_at,
                r.t3_thread_id AS thread_id, r.t3_environment_id AS environment_id, j.generation
         FROM agent_runs r LEFT JOIN t3_thread_settle_journal j ON j.agent_run_id = r.id
         WHERE r.id = ? AND r.host = 't3_thread' AND r.closed_at IS NOT NULL",
        [run_id.into()],
    ))
    .one(database)
    .await
    .map_err(write_failed)
}

pub(crate) async fn reopen(host: &ChatRunHost, run_id: &str) -> Result<(), RunReopenError> {
    let Some(observed) = closed_chat(&host.database, run_id).await? else {
        return Ok(());
    };
    let _turn = take_turn(run_id).await;
    let Some(current) = closed_chat(&host.database, run_id).await? else {
        return Ok(());
    };
    if current != observed {
        return Err(RunReopenError::Failed);
    }

    let endpoint = host
        .ready_endpoint()
        .map_err(|_| RunReopenError::HostUnavailable)?;
    if current.environment_id.as_deref() != Some(endpoint.environment_id()) {
        return Err(RunReopenError::HostUnavailable);
    }
    let thread_id = current
        .thread_id
        .as_deref()
        .ok_or(RunReopenError::ThreadGone)?;
    read_open_thread(&endpoint, thread_id).await?;

    let connection = host
        .access
        .open_connection(&endpoint)
        .await
        .map_err(|_| RunReopenError::HostUnavailable)?;
    let Some(before_send) = closed_chat(&host.database, run_id).await? else {
        return Ok(());
    };
    if before_send != current {
        return Err(RunReopenError::Failed);
    }
    ensure_current_endpoint(host, &endpoint)?;

    // An explicit new attempt gets a new id because T3 remembers definite
    // refusals. A lost reply is resolved by reading, without another send.
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let key = digest(&[
        run_id,
        thread_id,
        current.generation.as_deref().unwrap_or(&current.closed_at),
        &nonce,
    ]);
    let command = unsettle_thread(&format!("ticketry-unsettle-{key}"), thread_id);
    let confirmed = match connection.call(command.tag, command.payload).await {
        Ok(_) => confirm_accepted(&endpoint, thread_id).await?,
        Err(RpcError::Rejected { message, .. }) => return Err(RunReopenError::Refused { message }),
        Err(_) => false,
    };
    if !confirmed
        && read_open_thread(&endpoint, thread_id)
            .await?
            .projection
            .thread
            .is_settled()
    {
        return Err(RunReopenError::HostUnavailable);
    }
    ensure_current_endpoint(host, &endpoint)?;

    let transaction = host
        .database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await
        .map_err(write_failed)?;
    let Some(latest) = closed_chat(&transaction, run_id).await? else {
        // A watcher can reflect the T3 unsettle before this readback.
        transaction.rollback().await.map_err(write_failed)?;
        return Ok(());
    };
    if latest != current {
        transaction.rollback().await.map_err(write_failed)?;
        return Err(RunReopenError::Failed);
    }
    let published = record_chat_reopen_in(
        &transaction,
        &host.runs,
        run_id,
        &current.issue_id,
        &current.closed_at,
        &chrono::Utc::now().to_rfc3339(),
    )
    .await
    .map_err(write_failed)?;
    transaction.commit().await.map_err(write_failed)?;
    if published {
        host.runs.lifecycle().events().wake_committed();
    }
    Ok(())
}

async fn read_open_thread(
    endpoint: &SupervisedEndpoint,
    thread_id: &str,
) -> Result<ThreadSnapshot, RunReopenError> {
    match fetch_snapshot(endpoint.origin(), &endpoint.bearer_token(), thread_id).await {
        SnapshotRead::Present(snapshot)
            if snapshot.projection.thread.closure() == ThreadClosure::Open =>
        {
            Ok(snapshot)
        }
        SnapshotRead::Missing | SnapshotRead::Present(_) => Err(RunReopenError::ThreadGone),
        SnapshotRead::Unreachable => Err(RunReopenError::HostUnavailable),
    }
}

async fn confirm_accepted(
    endpoint: &SupervisedEndpoint,
    thread_id: &str,
) -> Result<bool, RunReopenError> {
    tokio::time::timeout(READ_BACK_LIMIT, async {
        loop {
            match read_open_thread(endpoint, thread_id).await {
                Ok(snapshot) if !snapshot.projection.thread.is_settled() => return Ok(true),
                Err(RunReopenError::ThreadGone) => return Err(RunReopenError::ThreadGone),
                _ => tokio::time::sleep(READ_BACK_INTERVAL).await,
            }
        }
    })
    .await
    .unwrap_or(Ok(false))
}

fn ensure_current_endpoint(
    host: &ChatRunHost,
    endpoint: &Arc<SupervisedEndpoint>,
) -> Result<(), RunReopenError> {
    if host
        .ready_endpoint()
        .ok()
        .is_some_and(|current| Arc::ptr_eq(&current, endpoint))
    {
        Ok(())
    } else {
        Err(RunReopenError::HostUnavailable)
    }
}

fn write_failed(error: impl std::fmt::Display) -> RunReopenError {
    eprintln!("[chat-host] reopen storage: {error}");
    RunReopenError::Failed
}

#[cfg(test)]
#[path = "chat_reopen_tests.rs"]
mod tests;

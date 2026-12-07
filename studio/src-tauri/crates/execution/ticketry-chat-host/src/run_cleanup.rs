//! Confirming a chat run's cleanup: no active T3 run is left on its thread,
//! the run's server is switched off for the thread and removed from T3's
//! settings, and the cleanup journal row is confirmed.
//!
//! Shared by `end_and_confirm`, which waits for the thread to go idle within
//! the handoff readiness timeout (capped at 780 s so a waiting launch's lease
//! still holds), and the recovery drain, which never waits and tries again
//! on its next pass. A Conversation has no server, so for it only the
//! interrupt step applies. Threads are never archived or deleted.

use std::time::Duration;

use ticketry_launch::RunHostError;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::CommandJournal;
use crate::launch_participant::mint_id;
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::set_tool_override;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_interrupt::{interrupt_active_runs, Interrupted};
use crate::run_servers::{remove, server_for_run};
use crate::run_threads::{launch_unsettled, thread_for_run};
use crate::thread_projection::{read_projection, ProjectionRead};

const WAIT_CAP: Duration = Duration::from_secs(780);
const IDLE_POLL: Duration = Duration::from_millis(250);

/// What a cleanup proved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CleanupConfirmation {
    Done,
    Pending(&'static str),
}

/// The wait `end_and_confirm` allows a busy thread.
pub(crate) fn idle_bound() -> Duration {
    crate::launch_fence::readiness_timeout().min(WAIT_CAP)
}

/// Interrupts the run's active T3 runs. `Some(true)` when none is left,
/// `Some(false)` when one may be, `None` when nothing could be read.
pub(crate) async fn stop_thread_work(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Option<bool> {
    let thread_id = thread_for_run(&host.database, endpoint.environment_id(), agent_run_id).await;
    let Some(thread_id) = thread_id else {
        return Some(true);
    };
    let bearer = endpoint.bearer_token();
    let projection = match read_projection(endpoint.origin(), &bearer, &thread_id).await {
        ProjectionRead::Present(projection) => projection,
        ProjectionRead::Missing => return Some(true),
        ProjectionRead::Unreachable => return None,
    };
    if projection.active_runs().next().is_none() {
        return Some(true);
    }
    let connection = RpcConnection::open(endpoint.origin(), &bearer).await.ok()?;
    let interrupted = interrupt_active_runs(
        &host.database,
        &connection,
        agent_run_id,
        &thread_id,
        &projection,
        "ticketry_cleanup",
    )
    .await;
    match interrupted {
        Ok(Interrupted::Settled { .. }) => {
            match read_projection(endpoint.origin(), &bearer, &thread_id).await {
                ProjectionRead::Present(after) => Some(after.active_runs().next().is_none()),
                ProjectionRead::Missing => Some(true),
                ProjectionRead::Unreachable => Some(false),
            }
        }
        Ok(Interrupted::Unconfirmed) => Some(false),
        Err(error) => {
            eprintln!("[chat-host] cleanup interrupt: {error}");
            Some(false)
        }
    }
}

/// With the thread idle: the run's server off for its thread, removed, and
/// the cleanup row confirmed. A thread T3 no longer has needs no override.
pub(crate) async fn finish_cleanup(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Result<CleanupConfirmation, RunHostError> {
    if let Some(server) = server_for_run(&host.database, agent_run_id)
        .await
        .map_err(storage)?
    {
        let connection = RpcConnection::open(endpoint.origin(), &endpoint.bearer_token())
            .await
            .map_err(pending)?;
        if let Some(thread_id) =
            thread_for_run(&host.database, endpoint.environment_id(), agent_run_id).await
        {
            let command = set_tool_override(&mint_id("ticketry-tools"), &thread_id, &server, false);
            match connection.call(command.tag, command.payload).await {
                // A refusal is a thread T3 no longer holds.
                Ok(_) | Err(RpcError::Rejected { .. }) => {}
                Err(_) => {
                    return Ok(CleanupConfirmation::Pending(
                        "the override was not switched off",
                    ))
                }
            }
        }
        let Ok(settings) = host.access.settings_connection(endpoint).await else {
            return Ok(CleanupConfirmation::Pending(
                "the run server was not removed",
            ));
        };
        let removed = remove(&settings.connection, &host.database, &server).await;
        settings.close().await;
        if removed.is_err() {
            return Ok(CleanupConfirmation::Pending(
                "the run server was not removed",
            ));
        }
    }
    CommandJournal::mark_cleanup_done(&host.database, agent_run_id)
        .await
        .map_err(storage)?;
    Ok(CleanupConfirmation::Done)
}

/// Interrupts, waits up to `wait` for the thread to go idle, then finishes.
/// A launch still prepared or leased may yet create the thread, so while
/// one is unsettled the cleanup stays pending.
pub(crate) async fn confirm_cleanup(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    wait: Duration,
) -> Result<CleanupConfirmation, RunHostError> {
    if launch_unsettled(&host.database, agent_run_id)
        .await
        .map_err(storage)?
    {
        return Ok(CleanupConfirmation::Pending(
            "a sender still holds the launch",
        ));
    }
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match stop_thread_work(host, endpoint, agent_run_id).await {
            Some(true) => break,
            None => return Ok(CleanupConfirmation::Pending("the thread could not be read")),
            Some(false) if tokio::time::Instant::now() >= deadline => {
                return Ok(CleanupConfirmation::Pending("the thread did not go idle"))
            }
            Some(false) => tokio::time::sleep(IDLE_POLL).await,
        }
    }
    finish_cleanup(host, endpoint, agent_run_id).await
}

#[cfg(test)]
#[path = "run_cleanup_tests.rs"]
mod tests;

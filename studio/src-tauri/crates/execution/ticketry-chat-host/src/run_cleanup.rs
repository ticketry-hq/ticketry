//! Confirming a chat run's cleanup: no active T3 run is left on its thread or
//! on any child thread its agent started, the run's server is switched off
//! for the thread and removed from T3's settings, and the cleanup journal row
//! is confirmed.
//!
//! Shared by `end_and_confirm`, which waits for every thread to go idle within
//! one bound, the handoff readiness timeout (capped at 780 s so a waiting
//! launch's lease still holds), and the recovery drain, which never waits and
//! tries again on its next pass. A ticket run's children are read once, from
//! the shell snapshot and the thread family, before anything is switched off;
//! a child T3 no longer has counts as gone. A Conversation has no server, so
//! for it only the interrupt step on its own thread applies. Threads are
//! never archived or deleted.

use std::time::Duration;

use ticketry_launch::RunHostError;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::child_threads::{child_threads, RunThread};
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

/// Interrupts the run's active T3 runs on its own thread. `Some(true)` when
/// none is left, `Some(false)` when one may be, `None` when nothing could be
/// read.
pub(crate) async fn stop_thread_work(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Option<bool> {
    let thread_id = thread_for_run(&host.database, endpoint.environment_id(), agent_run_id).await;
    let Some(thread_id) = thread_id else {
        return Some(true);
    };
    stop_one_thread(host, endpoint, agent_run_id, &thread_id).await
}

/// The run's thread and, for a ticket run, every child thread, read once
/// before anything is switched off. `Err` when the children cannot be read.
pub(crate) async fn run_and_child_threads(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Result<Vec<String>, &'static str> {
    let thread_id = thread_for_run(&host.database, endpoint.environment_id(), agent_run_id).await;
    let Some(thread_id) = thread_id else {
        return Ok(Vec::new());
    };
    let server = server_for_run(&host.database, agent_run_id)
        .await
        .map_err(|_| "the run server could not be read")?;
    let mut threads = vec![thread_id.clone()];
    if let Some(server_name) = server {
        let run = RunThread {
            thread_id,
            server_name,
        };
        let children = child_threads(endpoint.origin(), &endpoint.bearer_token(), &run)
            .await
            .map_err(|_| "the child threads could not be read")?;
        threads.extend(children);
    }
    Ok(threads)
}

/// One pass over `threads`: interrupts each one's active runs and keeps
/// only those still busy. `Some(true)` once none is left, `None` when a
/// thread could not be read.
pub(crate) async fn stop_threads(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    threads: &mut Vec<String>,
) -> Option<bool> {
    let mut busy = Vec::new();
    for thread_id in threads.drain(..) {
        if !stop_one_thread(host, endpoint, agent_run_id, &thread_id).await? {
            busy.push(thread_id);
        }
    }
    *threads = busy;
    Some(threads.is_empty())
}

/// Interrupts one thread's active runs; a thread T3 no longer has is idle.
async fn stop_one_thread(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    thread_id: &str,
) -> Option<bool> {
    let bearer = endpoint.bearer_token();
    let projection = match read_projection(endpoint.origin(), &bearer, thread_id).await {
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
        thread_id,
        &projection,
        "ticketry_cleanup",
    )
    .await;
    match interrupted {
        Ok(Interrupted::Settled { .. }) => {
            match read_projection(endpoint.origin(), &bearer, thread_id).await {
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

/// Reads the children, interrupts, waits up to `wait` for the run's thread
/// and every child to go idle, then finishes.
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
    let mut threads = match run_and_child_threads(host, endpoint, agent_run_id).await {
        Ok(threads) => threads,
        Err(reason) => return Ok(CleanupConfirmation::Pending(reason)),
    };
    // One bound for the run's thread and every child together.
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match stop_threads(host, endpoint, agent_run_id, &mut threads).await {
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

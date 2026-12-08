//! Confirming a chat run's cleanup: no active T3 run is left on its thread or
//! on any child thread its agent started, the run's server is switched off
//! for the thread and removed from T3's settings, and the cleanup journal row
//! is confirmed.
//!
//! Shared by `end_and_confirm`, which waits for every thread to go idle within
//! one bound, the handoff readiness timeout (capped at 780 s so a waiting
//! launch's lease still holds), and the recovery drain, which never waits and
//! tries again on its next pass. A ticket run's children are read from the
//! shell snapshot and the thread family before anything is switched off, and
//! read again once every thread is idle: an interrupt takes effect late, so
//! the run's turn may still start a child or wake an idle one. Only a re-read
//! that finds no new thread, with every thread still idle, confirms. A child
//! T3 no longer has counts as gone. A Conversation has no server, so for it
//! only the interrupt step on its own thread applies. Threads are never
//! archived or deleted.

use std::time::Duration;

use ticketry_launch::RunHostError;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::child_threads::{child_threads, RunServerThread};
use crate::command_journal::CommandJournal;
use crate::launch_participant::mint_id;
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::set_tool_override;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_interrupt::{interrupt_active_runs, Interrupted};
use crate::run_servers::{remove, server_for_run};
use crate::run_threads::{launch_unsettled, thread_for_run, RunThread};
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
/// read, which includes a run this endpoint cannot identify (another
/// environment's, or a run row that could not be read).
pub(crate) async fn stop_thread_work(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Option<bool> {
    match thread_for_run(&host.database, endpoint.environment_id(), agent_run_id).await {
        Ok(RunThread::Thread(thread_id)) => {
            stop_one_thread(host, endpoint, agent_run_id, &thread_id).await
        }
        Ok(RunThread::NoThread) => Some(true),
        Ok(RunThread::OtherEnvironment) | Err(_) => None,
    }
}

/// The run's own thread, `None` when it has none; `Err` when this endpoint
/// cannot identify the run, so nothing may be confirmed for it.
async fn own_thread(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Result<Option<String>, &'static str> {
    match thread_for_run(&host.database, endpoint.environment_id(), agent_run_id).await {
        Ok(RunThread::Thread(thread_id)) => Ok(Some(thread_id)),
        Ok(RunThread::NoThread) => Ok(None),
        Ok(RunThread::OtherEnvironment) => Err("the run is on another chat server"),
        Err(_) => Err("the run could not be read"),
    }
}

/// The run's thread and, for a ticket run, every child thread, read before
/// anything is switched off. `Err` when the children cannot be read.
pub(crate) async fn run_and_child_threads(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Result<Vec<String>, &'static str> {
    let Some(thread_id) = own_thread(host, endpoint, agent_run_id).await? else {
        return Ok(Vec::new());
    };
    let server = server_for_run(&host.database, agent_run_id)
        .await
        .map_err(|_| "the run server could not be read")?;
    let mut threads = vec![thread_id.clone()];
    if let Some(server_name) = server {
        let run = RunServerThread {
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

/// One pass over every thread seen so far: interrupts each one's active
/// runs. An idle thread stays tracked, since the run's turn may wake it
/// again. `Some(true)` when every thread read idle in this pass, `None` when
/// a thread could not be read.
pub(crate) async fn stop_threads(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    threads: &[String],
) -> Option<bool> {
    let mut idle = true;
    for thread_id in threads {
        idle &= stop_one_thread(host, endpoint, agent_run_id, thread_id).await?;
    }
    Some(idle)
}

/// After a pass found `threads` idle: reads the run's children again, adds
/// any new one to `threads`, and passes over them all once more. `Ok(true)`
/// only when the re-read added nothing and every thread is still idle.
pub(crate) async fn confirm_idle(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    threads: &mut Vec<String>,
) -> Result<bool, &'static str> {
    let mut added = false;
    for thread_id in run_and_child_threads(host, endpoint, agent_run_id).await? {
        if !threads.contains(&thread_id) {
            threads.push(thread_id);
            added = true;
        }
    }
    let idle = stop_threads(host, endpoint, agent_run_id, threads)
        .await
        .ok_or("the thread could not be read")?;
    Ok(idle && !added)
}

/// Interrupts one thread's active runs; a thread T3 no longer has is idle.
async fn stop_one_thread(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    thread_id: &str,
) -> Option<bool> {
    let bearer = endpoint.bearer_token();
    // Held queued runs that never started are stopped already.
    let projection = match read_projection(endpoint.origin(), &bearer, thread_id).await {
        ProjectionRead::Present(projection) => projection.without_held_unstarted_runs(),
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
                ProjectionRead::Present(after) => Some(
                    after
                        .without_held_unstarted_runs()
                        .active_runs()
                        .next()
                        .is_none(),
                ),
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
        let thread_id = match own_thread(host, endpoint, agent_run_id).await {
            Ok(thread_id) => thread_id,
            Err(reason) => return Ok(CleanupConfirmation::Pending(reason)),
        };
        if let Some(thread_id) = thread_id {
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
/// and every child to go idle and stay so on a re-read, then finishes.
/// A launch still prepared or leased may yet create the thread, so while
/// one is unsettled the cleanup stays pending.
pub(crate) async fn confirm_cleanup(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
    wait: Duration,
) -> Result<CleanupConfirmation, RunHostError> {
    // One bound from here: the child reads, every pass and the re-read. A
    // step cut off at the deadline is a step whose answer never came. Never
    // under one poll, so a check of threads already idle always completes.
    let deadline = tokio::time::Instant::now() + wait.max(IDLE_POLL);
    if launch_unsettled(&host.database, agent_run_id)
        .await
        .map_err(storage)?
    {
        return Ok(CleanupConfirmation::Pending(
            "a sender still holds the launch",
        ));
    }
    let stopped =
        tokio::time::timeout_at(deadline, stop_until_idle(host, endpoint, agent_run_id)).await;
    match stopped {
        Err(_) => Ok(CleanupConfirmation::Pending("the thread did not go idle")),
        Ok(Err(reason)) => Ok(CleanupConfirmation::Pending(reason)),
        Ok(Ok(())) => finish_cleanup(host, endpoint, agent_run_id).await,
    }
}

/// Interrupts and polls until every thread is idle and a re-read confirms.
async fn stop_until_idle(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    agent_run_id: &str,
) -> Result<(), &'static str> {
    let mut threads = run_and_child_threads(host, endpoint, agent_run_id).await?;
    loop {
        let idle = stop_threads(host, endpoint, agent_run_id, &threads)
            .await
            .ok_or("the thread could not be read")?;
        if idle && confirm_idle(host, endpoint, agent_run_id, &mut threads).await? {
            return Ok(());
        }
        tokio::time::sleep(IDLE_POLL).await;
    }
}

#[cfg(test)]
#[path = "run_cleanup_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "run_cleanup_restart_tests.rs"]
mod restart_tests;

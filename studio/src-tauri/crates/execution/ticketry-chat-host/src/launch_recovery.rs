//! [`ChatLaunchRecovery`]: resolves chat launches, follow-ups and cleanups
//! that have no recorded answer, by reading T3 first.
//!
//! A due launch is claimed before anything is read, so of two concurrent
//! passes only the one that wins the lease acts. Then the thread decides:
//! missing ⇒ resend `launchThread` with the saved ids; present with the first
//! message ⇒ check the folder and adopt; present without it ⇒ a defect, left
//! for the next pass. A cleanup-pending effect is never adopted: its active T3
//! runs are interrupted and its cleanup recorded. Passes run on every Ready
//! transition and on a periodic tick; errors are logged per item and never
//! propagate.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use ticketry_runs::{CleanupProgress, LaunchEffectRecord, RunHostKind};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CommandJournal, CommandKind};
use crate::host_status::ChatHostStatus;
use crate::launch_service::ChatRunHost;
use crate::launch_settlement::settle_failed;
use crate::orchestration_commands::DISPATCH_COMMAND;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_interrupt::{interrupt_active_runs, Interrupted};
use crate::thread_projection::{read_projection, ProjectionRead};

/// Proposed periodic pass interval while the host stays Ready.
const RECOVERY_TICK: Duration = Duration::from_secs(60);
const RECOVERY_BATCH: u64 = 50;
const LEASE_SECONDS: i64 = 120;

/// What one pass did, for tests and logs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecoveryPass {
    pub(crate) resent: usize,
    pub(crate) adopted: usize,
    pub(crate) skipped: usize,
    pub(crate) deferred: usize,
    pub(crate) failed: usize,
    pub(crate) cleaned: usize,
    pub(crate) follow_ups: usize,
}

/// Recovery for one chat host.
pub struct ChatLaunchRecovery {
    host: Arc<ChatRunHost>,
    lease_owner: String,
}

impl std::fmt::Debug for ChatLaunchRecovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatLaunchRecovery").finish_non_exhaustive()
    }
}

fn log(context: &str, error: impl std::fmt::Display) {
    eprintln!("[chat-host] recovery {context}: {error}");
}

impl ChatLaunchRecovery {
    pub fn new(host: Arc<ChatRunHost>) -> Arc<Self> {
        Arc::new(Self {
            host,
            lease_owner: format!("t3-chat-recovery:{}", uuid::Uuid::new_v4().simple()),
        })
    }

    /// Runs a pass on every transition into Ready and every tick while Ready,
    /// until `status` closes.
    pub fn spawn(self: Arc<Self>, mut status: watch::Receiver<ChatHostStatus>) -> JoinHandle<()> {
        tokio::spawn(async move {
            let start = tokio::time::Instant::now() + RECOVERY_TICK;
            let mut tick = tokio::time::interval_at(start, RECOVERY_TICK);
            let mut was_ready = false;
            loop {
                let ready = *status.borrow_and_update() == ChatHostStatus::Ready;
                if ready && !was_ready {
                    self.reconcile().await;
                }
                was_ready = ready;
                tokio::select! {
                    changed = status.changed() => if changed.is_err() { break },
                    _ = tick.tick() => if was_ready { self.reconcile().await },
                }
            }
        })
    }

    /// One pass; a host that is not Ready is left alone.
    pub async fn reconcile(&self) {
        self.pass().await;
    }

    pub(crate) async fn pass(&self) -> RecoveryPass {
        let mut pass = RecoveryPass::default();
        let Ok(endpoint) = self.host.ready_endpoint() else {
            return pass;
        };
        match self
            .host
            .runs
            .effects()
            .due_for_host(RunHostKind::T3Thread, RECOVERY_BATCH)
            .await
        {
            Ok(effects) => {
                for effect in effects {
                    if effect.state == "cleanup_pending" {
                        self.clean_effect(&endpoint, &effect, &mut pass).await;
                    } else {
                        self.recover_launch(&endpoint, &effect, &mut pass).await;
                    }
                }
            }
            Err(error) => log("scan", error),
        }
        self.replay_follow_ups(&endpoint, &mut pass).await;
        self.drain_cleanups(&endpoint, &mut pass).await;
        pass
    }

    async fn defer(&self, effect_id: &str, code: &str, message: &str, pass: &mut RecoveryPass) {
        pass.deferred += 1;
        if let Err(error) = self
            .host
            .runs
            .effects()
            .defer_claim(effect_id, &self.lease_owner, code, message, json!({}))
            .await
        {
            log("defer", error);
        }
    }

    async fn recover_launch(
        &self,
        endpoint: &SupervisedEndpoint,
        effect: &LaunchEffectRecord,
        pass: &mut RecoveryPass,
    ) {
        let effects = self.host.runs.effects();
        if effects
            .claim(&effect.effect_id, &self.lease_owner, LEASE_SECONDS)
            .await
            .is_err()
        {
            // Another pass, or the launch itself, holds it.
            pass.skipped += 1;
            return;
        }
        let launch = match self.host.journaled_launch(&effect.agent_run_id).await {
            Ok(launch) => launch,
            Err(error) => {
                log("journal", &error);
                // Only a clean read proves the command was never journaled;
                // anything else may hide a live launch, so it waits.
                let absent = matches!(
                    CommandJournal::launch_command(&self.host.database, &effect.agent_run_id).await,
                    Ok(None)
                );
                if !absent {
                    self.defer(
                        &effect.effect_id,
                        "chat_launch_storage",
                        "The chat launch could not be read.",
                        pass,
                    )
                    .await;
                    return;
                }
                // Its thread may still be running in T3, so cleanup stays open.
                let message = "The chat launch lost its journaled command.";
                if settle_failed(
                    &self.host.runs,
                    &effect.effect_id,
                    &self.lease_owner,
                    "chat_launch_unjournaled",
                    message,
                    false,
                )
                .await
                .is_ok()
                {
                    pass.failed += 1;
                }
                return;
            }
        };
        let bearer = endpoint.bearer_token();
        let command = &launch.command;
        match read_projection(endpoint.origin(), &bearer, &command.thread_id).await {
            ProjectionRead::Unreachable => {
                self.defer(
                    &effect.effect_id,
                    "chat_host_unreachable",
                    "The thread could not be read.",
                    pass,
                )
                .await;
            }
            ProjectionRead::Missing => {
                let sent = self
                    .host
                    .send_launch(endpoint, &effect.effect_id, &self.lease_owner, &launch)
                    .await;
                match sent {
                    Ok(()) => pass.resent += 1,
                    Err(ticketry_launch::RunHostError::Rejected { .. }) => pass.failed += 1,
                    Err(error) => log("resend", error),
                }
            }
            ProjectionRead::Present(projection)
                if command
                    .message_id
                    .as_deref()
                    .is_some_and(|id| projection.holds_message(id)) =>
            {
                if let Err(error) =
                    CommandJournal::mark_accepted(&self.host.database, &command.command_id, None)
                        .await
                {
                    log("accept", error);
                }
                let Ok(connection) = RpcConnection::open(endpoint.origin(), &bearer).await else {
                    self.defer(
                        &effect.effect_id,
                        "chat_host_unreachable",
                        "No connection.",
                        pass,
                    )
                    .await;
                    return;
                };
                match self
                    .host
                    .settle_present(
                        &connection,
                        &effect.effect_id,
                        &self.lease_owner,
                        &command.agent_run_id,
                        &command.thread_id,
                        &launch.inputs.folder,
                        &projection,
                        true,
                    )
                    .await
                {
                    Ok(()) => pass.adopted += 1,
                    Err(ticketry_launch::RunHostError::Rejected { .. }) => pass.failed += 1,
                    Err(error) => log("adopt", error),
                }
            }
            ProjectionRead::Present(_) => {
                log(
                    "launch",
                    "the thread exists without its first message; left pending",
                );
                self.defer(
                    &effect.effect_id,
                    "chat_launch_unconfirmed",
                    "The thread exists without its first message.",
                    pass,
                )
                .await;
            }
        }
    }

    /// A failed launch whose T3 work may survive: interrupt, never adopt.
    async fn clean_effect(
        &self,
        endpoint: &SupervisedEndpoint,
        effect: &LaunchEffectRecord,
        pass: &mut RecoveryPass,
    ) {
        let progress = match self.stop_thread_work(endpoint, &effect.agent_run_id).await {
            Some(true) => CleanupProgress::Complete,
            Some(false) => CleanupProgress::Pending {
                evidence: json!({"t3": "interrupt unconfirmed"}),
            },
            None => return,
        };
        let complete = progress == CleanupProgress::Complete;
        match self
            .host
            .runs
            .effects()
            .record_cleanup_progress(&effect.effect_id, progress)
            .await
        {
            Ok(_) if complete => pass.cleaned += 1,
            Ok(_) => {}
            Err(error) => log("cleanup", error),
        }
    }

    /// Interrupts the run's active T3 runs. `Some(true)` when none is left,
    /// `Some(false)` when one may be, `None` when nothing could be read.
    async fn stop_thread_work(
        &self,
        endpoint: &SupervisedEndpoint,
        agent_run_id: &str,
    ) -> Option<bool> {
        let thread_id = crate::run_threads::thread_for_run(
            &self.host.database,
            endpoint.environment_id(),
            agent_run_id,
        )
        .await;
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
            &self.host.database,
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
                log("interrupt", error);
                Some(false)
            }
        }
    }

    /// Ended runs recorded by the end transaction: stop their T3 work.
    async fn drain_cleanups(&self, endpoint: &SupervisedEndpoint, pass: &mut RecoveryPass) {
        let runs = match CommandJournal::pending_cleanups(&self.host.database).await {
            Ok(runs) => runs,
            Err(error) => return log("cleanups", error),
        };
        for run in runs {
            let state = match self.stop_thread_work(endpoint, &run).await {
                Some(true) => "confirmed",
                Some(false) => "interrupted",
                None => continue,
            };
            let marked = if state == "confirmed" {
                pass.cleaned += 1;
                CommandJournal::mark_cleanup_done(&self.host.database, &run).await
            } else {
                CommandJournal::mark_cleanup(&self.host.database, &run, state, None).await
            };
            if let Err(error) = marked {
                log("cleanup mark", error);
            }
        }
    }

    /// Follow-ups and interrupts with no answer: accepted when T3 holds the
    /// message, else resent with their saved command id.
    async fn replay_follow_ups(&self, endpoint: &SupervisedEndpoint, pass: &mut RecoveryPass) {
        let database = &self.host.database;
        let runs = match CommandJournal::runs_with_pending_follow_ups(database).await {
            Ok(runs) => runs,
            Err(error) => return log("follow-ups", error),
        };
        let bearer = endpoint.bearer_token();
        for run in runs {
            let Ok(commands) = CommandJournal::pending_for_run(database, &run).await else {
                continue;
            };
            let mut connection = None;
            for command in commands
                .iter()
                .filter(|c| c.kind != CommandKind::LaunchThread)
            {
                if command.kind == CommandKind::DispatchMessage {
                    let read =
                        read_projection(endpoint.origin(), &bearer, &command.thread_id).await;
                    let held = match &read {
                        ProjectionRead::Present(projection) => command
                            .message_id
                            .as_deref()
                            .is_some_and(|id| projection.holds_message(id)),
                        ProjectionRead::Missing => false,
                        ProjectionRead::Unreachable => break,
                    };
                    if held {
                        if CommandJournal::mark_accepted(database, &command.command_id, None)
                            .await
                            .unwrap_or(false)
                        {
                            pass.follow_ups += 1;
                        }
                        continue;
                    }
                }
                let Some(payload) = command
                    .payload
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                else {
                    let _ = CommandJournal::mark_rejected(
                        database,
                        &command.command_id,
                        "no saved payload to resend",
                    )
                    .await;
                    continue;
                };
                if connection.is_none() {
                    connection = RpcConnection::open(endpoint.origin(), &bearer).await.ok();
                }
                let Some(open) = connection.as_ref() else {
                    break;
                };
                let settled = match open.call(DISPATCH_COMMAND, payload).await {
                    Ok(reply) => {
                        let sequence = reply.get("sequence").and_then(Value::as_i64);
                        CommandJournal::mark_accepted(database, &command.command_id, sequence).await
                    }
                    Err(RpcError::Rejected { message, .. }) => {
                        CommandJournal::mark_rejected(database, &command.command_id, &message).await
                    }
                    Err(_) => break,
                };
                if settled.unwrap_or(false) {
                    pass.follow_ups += 1;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "launch_recovery_tests.rs"]
mod tests;

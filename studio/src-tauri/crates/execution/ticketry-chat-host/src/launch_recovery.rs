//! [`ChatLaunchRecovery`]: resolves chat launches, follow-ups and cleanups
//! that have no recorded answer, by reading T3 first.
//!
//! A due launch is claimed before anything is read, so of two concurrent
//! passes only the one that wins the lease acts. Then the thread decides:
//! missing ⇒ resend `launchThread` with the saved ids; present with the first
//! message ⇒ check the folder and adopt; present without it ⇒ a defect, left
//! for the next pass. A cleanup-pending effect is never adopted: its active T3
//! runs are interrupted and its cleanup recorded. A launch whose run has
//! ended is never sent or adopted: it is withdrawn to cleanup, never failed. Passes
//! run on every Ready transition and on a periodic tick; errors are logged
//! per item and never propagate.
//!
//! Every pass first reconciles the `ticketry-r<n>` run servers against T3's
//! settings (no ticket launch is allocated a name until one has), and a
//! ticket launch is resumed step by step in `launch_recovery_ticket.rs`.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use ticketry_runs::{BoardLaunchStartRefusal, CleanupProgress, LaunchEffectRecord, RunHostKind};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::CommandJournal;
use crate::host_status::ChatHostStatus;
use crate::launch_service::ChatRunHost;
use crate::launch_settlement::{settle_failed, withdraw_ended};
use crate::run_cleanup::stop_thread_work;
use crate::run_servers::{reconcile, thread_names};
use crate::run_threads::{has_ended, on_other_environment};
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
    /// Launches of runs the person ended, handed to the End's cleanup.
    pub(crate) withdrawn: usize,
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
                if !ready && was_ready {
                    // T3 may come back with other settings: reconcile again.
                    self.host.names.clear();
                }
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
        let Ok(endpoint) = self.host.checked_endpoint().await else {
            return pass;
        };
        self.reconcile_run_servers(&endpoint).await;
        match self
            .host
            .runs
            .effects()
            .due_for_host(RunHostKind::T3Thread, RECOVERY_BATCH)
            .await
        {
            Ok(effects) => {
                for effect in effects {
                    if on_other_environment(
                        &self.host.database,
                        endpoint.environment_id(),
                        &effect.agent_run_id,
                    )
                    .await
                    {
                        continue;
                    }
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
        self.drain_cleanups(&endpoint, &mut pass, None).await;
        pass
    }

    /// Run servers first, over a settings connection (D-3): while the names
    /// are unreconciled every pass retries.
    async fn reconcile_run_servers(&self, endpoint: &SupervisedEndpoint) {
        // Names held by threads are read first; unread, no name is handed out.
        let threads =
            match crate::shell_snapshot::fetch_shell(endpoint.origin(), &endpoint.bearer_token())
                .await
            {
                Ok(threads) => thread_names(&threads, self.host.names.scheme()),
                Err(_) => return log("run servers", "the thread list could not be read"),
            };
        let settings = match self.host.access.settings_connection(endpoint).await {
            Ok(settings) => settings,
            Err(error) => return log("run servers", error),
        };
        let reconciled = reconcile(
            &settings.connection,
            &self.host.database,
            &self.host.names,
            &threads,
            Some(endpoint.environment_id()),
        )
        .await;
        settings.close().await;
        if let Err(error) = reconciled {
            log("run servers", error);
        }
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

    async fn may_start_provider(
        &self,
        effect: &LaunchEffectRecord,
        pass: &mut RecoveryPass,
    ) -> bool {
        let refusal =
            ticketry_runs::board_launch_start_refusal(&self.host.database, &effect.request_id)
                .await
                .unwrap_or(Some(BoardLaunchStartRefusal::Retryable(
                    "remote_launch_storage_failed",
                )));
        let message = "The Board no longer authorizes this provider start.";
        match refusal {
            None => return true,
            Some(BoardLaunchStartRefusal::Retryable(code)) => {
                self.defer(&effect.effect_id, code, message, pass).await;
            }
            Some(BoardLaunchStartRefusal::Permanent(code)) => {
                // A thread or run server may already exist even though the
                // first message has not been sent. Use the ordinary cleanup.
                match settle_failed(
                    &self.host.runs,
                    &effect.effect_id,
                    &self.lease_owner,
                    code,
                    message,
                    false,
                )
                .await
                {
                    Ok(()) => pass.failed += 1,
                    Err(error) => log("settle Board refusal", error),
                }
            }
        }
        false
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
        match CommandJournal::launch_steps(&self.host.database, &effect.agent_run_id).await {
            Ok(Some(steps)) => {
                return self
                    .recover_ticket_launch(endpoint, effect, &steps, pass)
                    .await;
            }
            Ok(None) => {}
            Err(error) => {
                log("ticket steps", error);
                return self
                    .defer(
                        &effect.effect_id,
                        "chat_launch_storage",
                        "The chat launch could not be read.",
                        pass,
                    )
                    .await;
            }
        }
        match has_ended(&self.host.database, &effect.agent_run_id).await {
            Ok(false) => {}
            Ok(true) => {
                // The person ended the run first. The launch is withdrawn, not
                // failed, so the End stays the run's outcome; whatever an
                // earlier attempt started is interrupted by its cleanup.
                match withdraw_ended(
                    &self.host.runs,
                    &self.host.database,
                    &effect.effect_id,
                    &self.lease_owner,
                    &effect.agent_run_id,
                )
                .await
                {
                    Ok(()) => pass.withdrawn += 1,
                    Err(error) => log("withdraw", error),
                }
                return;
            }
            Err(error) => {
                log("run", error);
                self.defer(
                    &effect.effect_id,
                    "chat_launch_storage",
                    "The chat run could not be read.",
                    pass,
                )
                .await;
                return;
            }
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
                if !self.may_start_provider(effect, pass).await {
                    return;
                }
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
                let Ok(connection) = self.host.access.open_connection(endpoint).await else {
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
        let progress = match stop_thread_work(&self.host, endpoint, &effect.agent_run_id).await {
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
}

#[path = "launch_end_cleanup.rs"]
mod end_cleanup;
#[path = "launch_recovery_follow_ups.rs"]
mod follow_ups;
#[path = "launch_recovery_ticket.rs"]
mod ticket;

#[cfg(test)]
#[path = "launch_recovery_tests.rs"]
mod tests;

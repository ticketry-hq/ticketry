//! Keeps one sidecar alive for this data directory and publishes its status.
//!
//! The task brings the sidecar up (adopt or spawn, descriptor, pin, session,
//! settings patch), then watches it. A death or three failed polls restart it
//! under backoff: five restarts, 100 ms doubling to 1.6 s, then `GaveUp`. The
//! count resets only once a restarted sidecar passes a health poll, so one
//! that dies right after Ready still gives up. The give-up is resettable:
//! [`ChatHostSupervisor::restart`] or the 60 s probe starts the loop again. A
//! version mismatch spawns nothing and is reported until a Retry.
//! Status is the host's own and never Studio's service health.
//!
//! Every session dies with the watch that used it: it is revoked when the
//! sidecar dies, stops answering, is restarted or Ticketry stops, and after a
//! bring-up that was cancelled or failed.
//!
//! [`ChatHostSupervisor::shutdown`] stops the task and revokes the sessions
//! but leaves the sidecar running, so the next start adopts it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::auth_session::{AuthError, IssuedSession, Scopes, SessionLedger};
use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_bring_up::{bring_up, BringUpError, RunningHost};
use crate::host_config::{ChatHostConfig, SupervisorTiming};
use crate::host_health::{watch_health, Control, HealthEnd, HostSignals};
use crate::host_status::{ChatHostStatus, ChatHostStatusReason};
use crate::phone_access::PhoneAccess;
use crate::runtime_record::read_runtime_record;
use crate::sidecar_process::{stop_owned, stop_recorded};

/// How long quitting waits for the concurrent revokes. A session still
/// unrevoked then lapses at its TTL: 24 hours, or 10 minutes for settings.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

/// The handle to one profile's supervised sidecar.
pub struct ChatHostSupervisor {
    config: ChatHostConfig,
    signals: Arc<HostSignals>,
    ledger: SessionLedger,
    control: mpsc::UnboundedSender<Control>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for ChatHostSupervisor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatHostSupervisor")
            .field("origin", &self.config.origin())
            .field("status", &self.signals.status())
            .finish_non_exhaustive()
    }
}

impl ChatHostSupervisor {
    /// Starts supervising. Must be called inside a Tokio runtime.
    pub fn start(config: ChatHostConfig) -> Arc<Self> {
        let signals = Arc::new(HostSignals::new(ChatHostStatus::Starting));
        let ledger = SessionLedger::default();
        let (control, commands) = mpsc::unbounded_channel();
        let task = tokio::spawn(supervise(
            config.clone(),
            signals.clone(),
            ledger.clone(),
            commands,
        ));
        Arc::new(Self {
            config,
            signals,
            ledger,
            control,
            task: Mutex::new(Some(task)),
        })
    }

    pub fn config(&self) -> &ChatHostConfig {
        &self.config
    }

    pub fn status(&self) -> ChatHostStatus {
        self.signals.status()
    }

    /// Every status change. Later slices run their recovery on each Ready.
    pub fn subscribe_status(&self) -> watch::Receiver<ChatHostStatus> {
        self.signals.subscribe()
    }

    /// Phone pairing against this host's own T3 home. It does not check
    /// readiness: callers read `status()` first.
    pub fn phone_access(&self) -> PhoneAccess {
        PhoneAccess::for_config(self.config().clone())
    }

    /// The Ready sidecar's endpoint; `None` while it is not Ready.
    pub fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        self.signals.endpoint()
    }

    /// How many times the host has become Ready (see `HostSignals`).
    pub(crate) fn ready_epoch(&self) -> u64 {
        self.signals.ready_epoch()
    }

    /// Issues a session on this host's ledger, so the watch's revokes cover
    /// it if its user never revokes it.
    pub(crate) async fn issue_session(&self, scopes: Scopes) -> Result<IssuedSession, AuthError> {
        self.ledger.issue(&self.config, scopes).await
    }

    /// Revokes one session issued by [`Self::issue_session`].
    pub(crate) async fn revoke_session(&self, session_id: &str) {
        self.ledger.revoke(&self.config, session_id).await;
    }

    /// Brings the host up again now, clearing any give-up. An owned sidecar
    /// is stopped first. Over a version mismatch, the server recorded in this
    /// profile's T3 home is stopped once verified as the configured binary on
    /// the configured port, and the pinned release is spawned.
    pub fn restart(&self) {
        let _ = self.control.send(Control::Restart);
    }

    /// Stops supervising and revokes every session; the sidecar keeps
    /// running. Waits at most [`SHUTDOWN_WAIT`]; the revokes still running
    /// then are abandoned, counted in the log and left to lapse at their TTL.
    pub async fn shutdown(&self) {
        let _ = self.control.send(Control::Shutdown);
        let task = self.task.lock().unwrap().take();
        if let Some(mut task) = task {
            if tokio::time::timeout(SHUTDOWN_WAIT, &mut task)
                .await
                .is_err()
            {
                task.abort();
                let abandoned = self.ledger.outstanding().len();
                eprintln!(
                    "[chat-host] shutdown abandoned {abandoned} session revoke(s); \
                     they lapse at their TTL"
                );
            }
        }
    }
}

/// `base · 2^(attempt−1)`, capped.
pub(crate) fn restart_delay(timing: &SupervisorTiming, attempt: u32) -> Duration {
    let factor = 1u32 << attempt.saturating_sub(1).min(16);
    timing
        .restart_base_delay
        .saturating_mul(factor)
        .min(timing.restart_max_delay)
}

enum Next {
    /// A person asked for a Retry.
    Restart,
    /// The slow probe fired.
    Probe,
    Stop,
}

/// Waits for a Retry or the slow probe. `Stop` on shutdown.
async fn wait_for_reset(
    timing: &SupervisorTiming,
    control: &mut mpsc::UnboundedReceiver<Control>,
) -> Next {
    tokio::select! {
        command = control.recv() => match command {
            Some(Control::Restart) => Next::Restart,
            Some(Control::Shutdown) | None => Next::Stop,
        },
        () = tokio::time::sleep(timing.give_up_probe) => Next::Probe,
    }
}

async fn supervise(
    config: ChatHostConfig,
    signals: Arc<HostSignals>,
    ledger: SessionLedger,
    mut control: mpsc::UnboundedReceiver<Control>,
) {
    let timing = config.timing;
    let mut attempts = 0u32;
    loop {
        signals.not_ready(ChatHostStatus::Starting);
        let outcome = tokio::select! {
            outcome = bring_up(&config, &ledger) => outcome,
            command = control.recv() => {
                // The cancelled attempt may have issued sessions.
                ledger.revoke_all(&config).await;
                match command {
                    Some(Control::Restart) => { attempts = 0; continue; }
                    Some(Control::Shutdown) | None => return,
                }
            }
        };
        let failure = match outcome {
            Ok(mut running) => {
                signals.ready(running.endpoint.clone());
                let end =
                    watch_health(&mut running, &config, &ledger, &signals, &mut control).await;
                signals.not_ready(ChatHostStatus::Unreachable);
                // The session lives no longer than this watch, whatever ended it.
                ledger.revoke_all(&config).await;
                if running.healthy_polls > 0 {
                    attempts = 0;
                }
                match end {
                    HealthEnd::Shutdown => return,
                    HealthEnd::Restart => {
                        if let Some(child) = running.child.as_mut() {
                            stop_owned(child).await;
                        }
                        attempts = 0;
                        continue;
                    }
                    HealthEnd::Unresponsive => stop_unresponsive(&config, &mut running).await,
                    HealthEnd::Died => {}
                }
                Failure::Retry(ChatHostStatusReason::GaveUp)
            }
            Err(error) => {
                ledger.revoke_all(&config).await;
                match error {
                    BringUpError::VersionMismatch { found, expected } => {
                        Failure::Blocked(ChatHostStatus::VersionMismatch { found, expected })
                    }
                    BringUpError::Failed(reason) => {
                        Failure::Blocked(ChatHostStatus::Failed(reason))
                    }
                    BringUpError::Transient(reason) => Failure::Retry(reason),
                }
            }
        };
        let blocked = match failure {
            Failure::Blocked(status) => Some(status),
            Failure::Retry(reason) => {
                attempts += 1;
                (attempts > timing.max_restart_attempts).then_some(ChatHostStatus::Failed(reason))
            }
        };
        if let Some(status) = blocked {
            let mismatch = matches!(status, ChatHostStatus::VersionMismatch { .. });
            signals.not_ready(status);
            match wait_for_reset(&timing, &mut control).await {
                Next::Restart if mismatch => replace_mismatched(&config).await,
                Next::Restart | Next::Probe => {}
                Next::Stop => return,
            }
            attempts = 0;
            continue;
        }
        tokio::select! {
            command = control.recv() => match command {
                Some(Control::Restart) => attempts = 0,
                Some(Control::Shutdown) | None => return,
            },
            () = tokio::time::sleep(restart_delay(&timing, attempts)) => {}
        }
    }
}

/// How one pass of the loop ended.
enum Failure {
    /// Waits for a Retry or the slow probe.
    Blocked(ChatHostStatus),
    /// Counts toward the give-up, which reports this reason.
    Retry(ChatHostStatusReason),
}

/// Stops a sidecar that stopped answering: an owned child directly, an
/// adopted one only once it is verified as this home's sidecar.
async fn stop_unresponsive(config: &ChatHostConfig, running: &mut RunningHost) {
    match running.child.as_mut() {
        Some(child) => stop_owned(child).await,
        None => {
            if !stop_recorded(config, running.pid).await {
                eprintln!(
                    "[chat-host] left pid {} running: not verified as this home's sidecar",
                    running.pid
                );
            }
        }
    }
}

/// On an explicit Retry over a version mismatch: the server recorded in
/// Ticketry's own T3 home is stopped, once verified, so the pinned release
/// can be spawned. Nothing is stopped without a Retry.
async fn replace_mismatched(config: &ChatHostConfig) {
    let Some(record) = read_runtime_record(&config.runtime_record_path()) else {
        return;
    };
    if !stop_recorded(config, record.pid).await {
        eprintln!(
            "[chat-host] left pid {} running: not verified as this home's sidecar",
            record.pid
        );
    }
}

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;

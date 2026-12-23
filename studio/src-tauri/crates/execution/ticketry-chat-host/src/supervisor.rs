//! Keeps one sidecar alive for this data directory and publishes its status.
//!
//! The task brings the sidecar up (adopt or spawn, descriptor, pin, session,
//! settings patch), then watches it. A death or three failed polls restart it
//! under backoff: five restarts, 100 ms doubling to 1.6 s, then `GaveUp`. The
//! count resets only once a restarted sidecar passes a health poll, so one
//! that dies right after Ready still gives up. The give-up is resettable:
//! [`ChatHostSupervisor::restart`] or the 60 s probe starts the loop again. A
//! version mismatch spawns nothing and is reported until a Retry, except
//! one from a `t3` Ticketry installed in this data directory, which is
//! replaced at once (D-48). An install holds the loop off with
//! [`ChatHostSupervisor::hold`]; after an installed release first reaches
//! Ready, every other installed version is removed.
//! Status is the host's own and never Studio's service health.
//!
//! A Ready sidecar nobody uses rests (`sidecar_rest`): it is stopped while
//! the status and endpoint stay, and the first use starts it again.
//!
//! Every session dies with the watch that used it: it is revoked when the
//! sidecar dies, stops answering, is restarted or Ticketry stops, and after a
//! bring-up that was cancelled or failed.
//!
//! [`ChatHostSupervisor::shutdown`] stops the task and revokes the sessions
//! but leaves a running sidecar running, so the next start adopts it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::auth_session::{AuthError, IssuedSession, Scopes, SessionLedger};
use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_bring_up::{bring_up, BringUpError, RunningHost, SpawnSlot};
use crate::host_config::{ChatHostConfig, SupervisorTiming};
use crate::host_health::{Control, HealthEnd, HostSignals};
use crate::host_status::{ChatHostStatus, ChatHostStatusReason};
use crate::phone_access::PhoneAccess;
use crate::rest_state::SidecarInUse;
use crate::runtime_record::read_runtime_record;
use crate::install_layout::{remove_other_versions, RuntimeLayout};
use crate::sidecar_process::{is_our_sidecar, stop_owned, stop_recorded, SidecarIdentity};
use crate::sidecar_rest::watch_and_rest;
use crate::supervisor_hold::{wait_while_held, HoldGate, SupervisorHold};

/// How long quitting waits for the concurrent revokes. A session still
/// unrevoked then lapses at its TTL: 24 hours, or 10 minutes for settings.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

/// The handle to one profile's supervised sidecar.
pub struct ChatHostSupervisor {
    config: ChatHostConfig,
    signals: Arc<HostSignals>,
    ledger: SessionLedger,
    control: mpsc::UnboundedSender<Control>,
    holds: HoldGate,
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
        let holds = HoldGate::new();
        let task = tokio::spawn(supervise(
            config.clone(),
            signals.clone(),
            ledger.clone(),
            commands,
            holds.clone(),
        ));
        Arc::new(Self {
            config,
            signals,
            ledger,
            control,
            holds,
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

    /// True while the Ready host's unused sidecar is stopped; the first use
    /// starts it again.
    pub(crate) fn is_resting(&self) -> bool {
        self.signals.rest().is_resting()
    }

    /// Keeps the sidecar from resting until the returned value is dropped.
    pub(crate) fn use_sidecar(&self) -> SidecarInUse {
        self.signals.rest().use_sidecar()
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

    /// Holds the loop off until the returned hold is dropped: no bring-up,
    /// probe or Retry runs meanwhile. Call [`Self::restart`] after dropping it.
    pub fn hold(&self) -> SupervisorHold {
        self.holds.hold()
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

/// Waits for a Retry or the slow probe; neither counts while a hold is
/// alive. `Stop` on shutdown.
async fn wait_for_reset(
    timing: &SupervisorTiming,
    control: &mut mpsc::UnboundedReceiver<Control>,
    holds: &HoldGate,
) -> Next {
    loop {
        tokio::select! {
            command = control.recv() => match command {
                Some(Control::Restart) if !holds.held() => return Next::Restart,
                Some(Control::Restart) => {}
                Some(Control::Shutdown) | None => return Next::Stop,
            },
            () = tokio::time::sleep(timing.give_up_probe) => if !holds.held() {
                return Next::Probe;
            },
        }
    }
}

async fn supervise(
    config: ChatHostConfig,
    signals: Arc<HostSignals>,
    ledger: SessionLedger,
    mut control: mpsc::UnboundedReceiver<Control>,
    holds: HoldGate,
) {
    let timing = config.timing;
    let mut attempts = 0u32;
    let (mut older_replaced, mut others_removed) = (false, false);
    loop {
        if !wait_while_held(&holds, &mut control).await {
            return;
        }
        signals.not_ready(ChatHostStatus::Starting);
        let spawned = SpawnSlot::default();
        let outcome = tokio::select! {
            outcome = bring_up(&config, &ledger, &spawned, signals.rest()) => outcome,
            command = control.recv() => {
                // The cancelled attempt may have issued sessions.
                ledger.revoke_all(&config).await;
                match command {
                    Some(Control::Restart) => {
                        // A sidecar it spawned would run beside the next one.
                        // Shutdown leaves it running, to be adopted.
                        spawned.stop().await;
                        attempts = 0;
                        continue;
                    }
                    Some(Control::Shutdown) | None => return,
                }
            }
        };
        let failure = match outcome {
            Ok(mut running) => {
                signals.ready(running.endpoint.clone());
                older_replaced = false;
                if !others_removed {
                    others_removed = true;
                    remove_other_installed_versions(&config).await;
                }
                let end =
                    watch_and_rest(&mut running, &config, &ledger, &signals, &mut control, &holds)
                        .await;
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
                    HealthEnd::Died | HealthEnd::Unused => {}
                }
                Failure::Retry(ChatHostStatusReason::GaveUp)
            }
            Err(error) => {
                ledger.revoke_all(&config).await;
                match error {
                    BringUpError::VersionMismatch { .. }
                        if !older_replaced && replace_managed_older(&config).await =>
                    {
                        older_replaced = true;
                        continue;
                    }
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
            match wait_for_reset(&timing, &mut control, &holds).await {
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

/// A recorded sidecar running an older `t3` Ticketry installed in this data
/// directory is stopped at once, with no notice and no Retry (D-48).
async fn replace_managed_older(config: &ChatHostConfig) -> bool {
    let Some(record) = read_runtime_record(&config.runtime_record_path()) else {
        return false;
    };
    is_our_sidecar(config, record.pid).await == SidecarIdentity::ManagedOlder
        && stop_recorded(config, record.pid).await
}

/// After an installed release first reaches Ready, every other version
/// folder and record goes; the one in use never does.
async fn remove_other_installed_versions(config: &ChatHostConfig) {
    if config.expected_executable_sha256().is_none() {
        return;
    }
    let Some(keep) = config
        .executable()
        .parent()
        .and_then(|dir| dir.file_name())
        .map(|name| name.to_string_lossy().into_owned())
    else {
        return;
    };
    let layout = RuntimeLayout::new(config.chat_host_folder());
    let removed = tokio::task::spawn_blocking(move || remove_other_versions(&layout, &keep)).await;
    if !matches!(removed, Ok(Ok(()))) {
        eprintln!("[chat-host] could not remove every older installed version");
    }
}

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;

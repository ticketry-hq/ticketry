//! Keeps one sidecar alive for this data directory and publishes its status.
//!
//! The task brings the sidecar up (adopt or spawn, descriptor, pin, session,
//! settings patch), then watches it. A death or three failed polls restart it
//! under backoff (100 ms doubling to 1.6 s, five attempts), then `GaveUp`. The
//! give-up is resettable: [`ChatHostSupervisor::restart`] or the 60 s probe
//! starts the loop again. A version mismatch spawns nothing and is reported.
//! Status is the host's own and never Studio's service health.
//!
//! [`ChatHostSupervisor::shutdown`] stops the task and revokes the session but
//! leaves the sidecar running, so the next start adopts it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::auth_session::revoke_session;
use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_bring_up::{bring_up, BringUpError};
use crate::host_config::{ChatHostConfig, SupervisorTiming};
use crate::host_health::{watch_health, Control, HealthEnd, HostSignals};
use crate::host_status::{ChatHostStatus, ChatHostStatusReason};
use crate::sidecar_process::stop_owned;

const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);

/// The handle to one profile's supervised sidecar.
pub struct ChatHostSupervisor {
    config: ChatHostConfig,
    signals: Arc<HostSignals>,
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
        let (control, commands) = mpsc::unbounded_channel();
        let task = tokio::spawn(supervise(config.clone(), signals.clone(), commands));
        Arc::new(Self {
            config,
            signals,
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

    /// The Ready sidecar's endpoint; `None` while it is not Ready.
    pub fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        self.signals.endpoint()
    }

    /// Brings the host up again now, clearing any give-up.
    pub fn restart(&self) {
        let _ = self.control.send(Control::Restart);
    }

    /// Stops supervising and revokes the session; the sidecar keeps running.
    pub async fn shutdown(&self) {
        let _ = self.control.send(Control::Shutdown);
        let task = self.task.lock().unwrap().take();
        if let Some(mut task) = task {
            if tokio::time::timeout(SHUTDOWN_WAIT, &mut task)
                .await
                .is_err()
            {
                task.abort();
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
    Continue,
    Stop,
}

/// Waits for a Retry or the slow probe. `Stop` on shutdown.
async fn wait_for_reset(
    timing: &SupervisorTiming,
    control: &mut mpsc::UnboundedReceiver<Control>,
) -> Next {
    tokio::select! {
        command = control.recv() => match command {
            Some(Control::Restart) => Next::Continue,
            Some(Control::Shutdown) | None => Next::Stop,
        },
        () = tokio::time::sleep(timing.give_up_probe) => Next::Continue,
    }
}

async fn supervise(
    config: ChatHostConfig,
    signals: Arc<HostSignals>,
    mut control: mpsc::UnboundedReceiver<Control>,
) {
    let timing = config.timing;
    let mut attempts = 0u32;
    loop {
        signals.not_ready(ChatHostStatus::Starting);
        let outcome = tokio::select! {
            outcome = bring_up(&config) => outcome,
            command = control.recv() => match command {
                Some(Control::Restart) => { attempts = 0; continue; }
                Some(Control::Shutdown) | None => return,
            },
        };
        let blocked = match outcome {
            Ok(mut running) => {
                attempts = 0;
                signals.ready(running.endpoint.clone());
                let end = watch_health(&mut running, &config, &signals, &mut control).await;
                signals.not_ready(ChatHostStatus::Unreachable);
                match end {
                    HealthEnd::Shutdown => {
                        revoke_session(&config, running.endpoint.session_id()).await;
                        return;
                    }
                    HealthEnd::Restart => {
                        revoke_session(&config, running.endpoint.session_id()).await;
                        continue;
                    }
                    HealthEnd::Unresponsive => {
                        if let Some(child) = running.child.as_mut() {
                            stop_owned(child).await;
                        }
                    }
                    HealthEnd::Died => {}
                }
                None
            }
            Err(BringUpError::VersionMismatch { found, expected }) => {
                Some(ChatHostStatus::VersionMismatch { found, expected })
            }
            Err(BringUpError::Failed(reason)) => Some(ChatHostStatus::Failed(reason)),
            Err(BringUpError::Transient) => None,
        };
        if blocked.is_none() {
            attempts += 1;
        }
        let blocked = blocked.or_else(|| {
            (attempts >= timing.max_restart_attempts)
                .then_some(ChatHostStatus::Failed(ChatHostStatusReason::GaveUp))
        });
        if let Some(status) = blocked {
            signals.not_ready(status);
            match wait_for_reset(&timing, &mut control).await {
                Next::Continue => attempts = 0,
                Next::Stop => return,
            }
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

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;

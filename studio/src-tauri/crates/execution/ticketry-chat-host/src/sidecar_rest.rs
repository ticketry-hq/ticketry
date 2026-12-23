//! Rests a sidecar nobody uses: T3 is stopped, Ticketry listens on its port,
//! and the first use starts it again.
//!
//! An unused T3 holds about 300 MB. Nothing about the host changes while it
//! rests: the status stays Ready, and the endpoint and its session stay the
//! same, so chat views, phones and calls from this process work as before
//! after a start of about a second. Callers in this process wait on
//! [`RestState`]; everyone else is held by the [`WakeListener`].

use std::time::Duration;

use futures_util::future::join;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::auth_session::SessionLedger;
use crate::chat_endpoint::ChatEndpoint;
use crate::host_bring_up::{spawn_and_wait, RunningHost, SpawnSlot};
use crate::host_config::ChatHostConfig;
use crate::host_health::{reissue_session, watch_health, Control, HealthEnd, HostSignals};
use crate::rest_state::RestState;
use crate::sidecar_process::{is_our_sidecar, stop_owned, stop_recorded, SidecarIdentity};
use crate::sidecar_use::{has_callers, UseWatch};
use crate::supervisor_hold::HoldGate;
use crate::wake_listener::{HeldConnections, WakeListener};

/// Longer than the grace a stopping sidecar gets, so its port is free.
const PORT_WAIT: Duration = Duration::from_secs(8);
/// After a session could not be replaced while resting.
const REISSUE_RETRY: Duration = Duration::from_secs(60);

/// Watches `running` through every rest until it ends for another reason.
pub(crate) async fn watch_and_rest(
    running: &mut RunningHost,
    config: &ChatHostConfig,
    ledger: &SessionLedger,
    signals: &HostSignals,
    control: &mut mpsc::UnboundedReceiver<Control>,
    holds: &HoldGate,
) -> HealthEnd {
    let mut uses = config.timing.rest.map(UseWatch::new);
    loop {
        let end = watch_health(running, config, ledger, signals, control, &mut uses).await;
        if end != HealthEnd::Unused {
            return end;
        }
        let rest = Rest {
            config,
            ledger,
            signals,
            holds,
            state: signals.rest(),
        };
        rest.state.begin();
        let end = rest.until_used(running, control).await;
        rest.state.end();
        if let Some(end) = end {
            return end;
        }
        if let Some(uses) = &mut uses {
            uses.woken();
        }
    }
}

struct Rest<'a> {
    config: &'a ChatHostConfig,
    ledger: &'a SessionLedger,
    signals: &'a HostSignals,
    holds: &'a HoldGate,
    state: RestState,
}

impl Rest<'_> {
    /// `None` when the sidecar runs and is watched again.
    async fn until_used(
        &self,
        running: &mut RunningHost,
        control: &mut mpsc::UnboundedReceiver<Control>,
    ) -> Option<HealthEnd> {
        // A caller that found it running just before the rest began.
        if self.holds.held() || has_callers(running.pid, self.config.port()).await {
            return None;
        }
        // An adopted sidecar is stopped only once verified as this home's.
        if running.child.is_none()
            && is_our_sidecar(self.config, running.pid).await == SidecarIdentity::NotOurs
        {
            return None;
        }
        let ((), listener) = join(
            stop(self.config, running),
            WakeListener::take_over(self.config.port(), PORT_WAIT),
        )
        .await;
        let Ok(listener) = listener else {
            return Some(HealthEnd::Died);
        };
        eprintln!("[chat-host] sidecar resting: unused");
        let mut held = HeldConnections::default();
        let mut reissue_at =
            Instant::from_std(running.issued_at) + self.config.timing.session_reissue_after;
        loop {
            tokio::select! {
                command = control.recv() => return Some(ended_by(command)),
                () = self.state.wake_requested() => break,
                first = listener.first() => {
                    held = first.unwrap_or_default();
                    break;
                }
                () = tokio::time::sleep_until(reissue_at) => {
                    reissue_session(running, self.config, self.ledger, self.signals).await;
                    reissue_at = (Instant::from_std(running.issued_at)
                        + self.config.timing.session_reissue_after)
                        .max(Instant::now() + REISSUE_RETRY);
                }
            }
        }
        let address = listener.address();
        listener.close(&mut held);
        if self.holds.held() {
            // An install is replacing the executable: the supervisor waits.
            return Some(HealthEnd::Died);
        }
        let end = self.start(running, control).await;
        if end.is_none() {
            eprintln!("[chat-host] sidecar woken");
            held.join_to(address);
        }
        end
    }

    /// Starts the same home again under the session it already has.
    async fn start(
        &self,
        running: &mut RunningHost,
        control: &mut mpsc::UnboundedReceiver<Control>,
    ) -> Option<HealthEnd> {
        let spawned = SpawnSlot::default();
        let started = tokio::select! {
            started = spawn_and_wait(self.config, &spawned) => started,
            command = control.recv() => {
                let end = ended_by(command);
                if end == HealthEnd::Restart {
                    spawned.stop().await;
                }
                return Some(end);
            }
        };
        match started {
            Ok((pid, descriptor))
                if descriptor.environment_id == running.endpoint.environment_id() =>
            {
                running.child = spawned.take();
                running.pid = pid;
                None
            }
            // The supervisor's own bring-up finds and reports the reason.
            _ => {
                spawned.stop().await;
                Some(HealthEnd::Died)
            }
        }
    }
}

fn ended_by(command: Option<Control>) -> HealthEnd {
    match command {
        Some(Control::Restart) => HealthEnd::Restart,
        Some(Control::Shutdown) | None => HealthEnd::Shutdown,
    }
}

async fn stop(config: &ChatHostConfig, running: &mut RunningHost) {
    match running.child.take() {
        Some(mut child) => stop_owned(&mut child).await,
        None => {
            stop_recorded(config, running.pid).await;
        }
    }
}

#[cfg(test)]
#[path = "sidecar_rest_tests.rs"]
mod tests;

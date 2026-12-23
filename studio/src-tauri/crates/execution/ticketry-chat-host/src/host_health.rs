//! Watching a Ready sidecar, spawned or adopted alike, and publishing what is
//! seen: the status and the endpoint travel together, so the endpoint is
//! offered only while the status is Ready.
//!
//! A poll is healthy only when [`identify`] still finds this sidecar: its pid
//! in the runtime record, its environment id, the pinned release. Anything
//! else on the port counts as a failed poll.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::sync::{mpsc, watch};

use crate::auth_session::{Scopes, SessionLedger};
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::host_bring_up::RunningHost;
use crate::host_config::ChatHostConfig;
use crate::host_status::ChatHostStatus;
use crate::rest_state::RestState;
use crate::runtime_record::{identify, AdoptDecision};
use crate::sidecar_process::pid_alive;
use crate::sidecar_use::UseWatch;

/// What the supervisor task is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Restart,
    Shutdown,
}

/// Why a Ready sidecar stopped being watched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HealthEnd {
    Died,
    Unresponsive,
    /// Nobody has used it for a while: it may rest.
    Unused,
    Restart,
    Shutdown,
}

/// The status channel and the endpoint slot.
pub(crate) struct HostSignals {
    status: watch::Sender<ChatHostStatus>,
    endpoint: Mutex<Option<Arc<SupervisedEndpoint>>>,
    /// How many times the host has become Ready. A subscriber can miss a
    /// flap (the channel keeps only the latest status); the count cannot.
    ready_epoch: AtomicU64,
    rest: RestState,
    #[cfg(test)]
    pub(crate) history: Mutex<Vec<ChatHostStatus>>,
}

impl HostSignals {
    pub(crate) fn new(initial: ChatHostStatus) -> Self {
        Self {
            status: watch::Sender::new(initial),
            endpoint: Mutex::new(None),
            ready_epoch: AtomicU64::new(0),
            rest: RestState::running(),
            #[cfg(test)]
            history: Mutex::default(),
        }
    }

    fn send(&self, next: ChatHostStatus) {
        #[cfg(test)]
        self.history.lock().unwrap().push(next.clone());
        self.status.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    }

    /// Offers `endpoint` and counts a transition into Ready first, so a
    /// subscriber woken by Ready finds both. A session reissue while Ready
    /// is not a transition.
    pub(crate) fn ready(&self, endpoint: Arc<SupervisedEndpoint>) {
        *self.endpoint.lock().unwrap() = Some(endpoint);
        if self.status() != ChatHostStatus::Ready {
            self.ready_epoch.fetch_add(1, Ordering::SeqCst);
        }
        self.send(ChatHostStatus::Ready);
    }

    /// The number of transitions into Ready so far.
    pub(crate) fn ready_epoch(&self) -> u64 {
        self.ready_epoch.load(Ordering::SeqCst)
    }

    pub(crate) fn not_ready(&self, status: ChatHostStatus) {
        *self.endpoint.lock().unwrap() = None;
        self.send(status);
    }

    /// Whether the sidecar behind a Ready status is resting.
    pub(crate) fn rest(&self) -> RestState {
        self.rest.clone()
    }

    pub(crate) fn status(&self) -> ChatHostStatus {
        self.status.borrow().clone()
    }

    pub(crate) fn subscribe(&self) -> watch::Receiver<ChatHostStatus> {
        self.status.subscribe()
    }

    pub(crate) fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        self.endpoint.lock().unwrap().clone()
    }
}

fn has_died(running: &mut RunningHost) -> bool {
    match &mut running.child {
        Some(child) => !matches!(child.try_wait(), Ok(None)),
        None => !pid_alive(running.pid),
    }
}

/// True when the sidecar on the port is still `running`, unchanged.
async fn answers_as_itself(running: &RunningHost, config: &ChatHostConfig) -> bool {
    match identify(config, Some(running.pid)).await {
        AdoptDecision::Adopt { descriptor, .. } => {
            descriptor.environment_id == running.endpoint.environment_id()
        }
        AdoptDecision::Spawn(_) | AdoptDecision::VersionMismatch { .. } => false,
    }
}

/// Polls until the sidecar dies, stops answering as itself, or the task is
/// told to stop. Counts healthy polls on `running`.
pub(crate) async fn watch_health(
    running: &mut RunningHost,
    config: &ChatHostConfig,
    ledger: &SessionLedger,
    signals: &HostSignals,
    control: &mut mpsc::UnboundedReceiver<Control>,
    uses: &mut Option<UseWatch>,
) -> HealthEnd {
    let timing = config.timing;
    let mut failed_polls = 0;
    loop {
        tokio::select! {
            command = control.recv() => {
                return match command {
                    Some(Control::Restart) => HealthEnd::Restart,
                    Some(Control::Shutdown) | None => HealthEnd::Shutdown,
                };
            }
            () = tokio::time::sleep(timing.health_interval) => {}
        }
        if has_died(running) {
            return HealthEnd::Died;
        }
        if answers_as_itself(running, config).await {
            failed_polls = 0;
            running.healthy_polls = running.healthy_polls.saturating_add(1);
            signals.ready(running.endpoint.clone());
        } else {
            failed_polls += 1;
            signals.not_ready(ChatHostStatus::Unreachable);
            if failed_polls >= timing.failed_polls_before_restart {
                return HealthEnd::Unresponsive;
            }
            continue;
        }
        if running.issued_at.elapsed() >= timing.session_reissue_after {
            reissue_session(running, config, ledger, signals).await;
        }
        if signals.rest.is_in_use() {
            continue;
        }
        if let Some(uses) = uses {
            let environment_id = running.endpoint.environment_id();
            if uses
                .unused_long_enough(config, running.pid, environment_id)
                .await
            {
                return HealthEnd::Unused;
            }
        }
    }
}

/// Replaces the session before it lapses, then revokes the old one. The CLI
/// writes T3's store itself, so this also works while the sidecar rests.
pub(crate) async fn reissue_session(
    running: &mut RunningHost,
    config: &ChatHostConfig,
    ledger: &SessionLedger,
    signals: &HostSignals,
) {
    let Ok(session) = ledger.issue(config, Scopes::ORCHESTRATION).await else {
        return;
    };
    let previous = running.endpoint.clone();
    let endpoint = SupervisedEndpoint::new(
        config.clone(),
        previous.environment_id().to_owned(),
        session.session_id.clone(),
        session.token.clone(),
    );
    running.endpoint = Arc::new(endpoint.following(signals.rest()));
    running.issued_at = Instant::now();
    signals.ready(running.endpoint.clone());
    if let Some(session_id) = previous.session_id() {
        ledger.revoke(config, session_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::BearerToken;
    use crate::test_support::FakeT3;

    #[test]
    fn the_ready_epoch_counts_transitions_into_ready_not_reissues() {
        let fake = FakeT3::new();
        let endpoint = |session: &str| {
            Arc::new(SupervisedEndpoint::new(
                fake.config(1),
                "env-fake".into(),
                session.into(),
                BearerToken::new("tok".into()),
            ))
        };
        let signals = HostSignals::new(ChatHostStatus::Starting);
        assert_eq!(signals.ready_epoch(), 0);
        signals.ready(endpoint("sess-1"));
        signals.ready(endpoint("sess-2"));
        assert_eq!(signals.ready_epoch(), 1, "a reissue stays Ready");
        signals.not_ready(ChatHostStatus::Unreachable);
        signals.ready(endpoint("sess-2"));
        assert_eq!(signals.ready_epoch(), 2);
    }
}

//! Whether the built-in sidecar is running or resting, and how a caller in
//! this process asks for it back.
//!
//! A resting sidecar is still Ready: its status, endpoint and session stay
//! published, because the first use starts it again (`sidecar_rest`). Callers
//! wait here instead of finding the port closed while T3 is starting.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{watch, Notify};
use tokio::time::Instant;

/// How long a caller waits for a resting sidecar, past the supervisor's own
/// ready timeout.
const WAKE_WAIT: Duration = Duration::from_secs(35);

/// Shared by the supervisor, which moves it, and the endpoint it publishes.
#[derive(Clone, Debug)]
pub(crate) struct RestState {
    resting: Arc<watch::Sender<bool>>,
    wake: Arc<Notify>,
    in_use: Arc<AtomicUsize>,
    needed_until: Arc<Mutex<Option<Instant>>>,
}

/// Work that calls the sidecar more than once, with pauses in which nothing
/// else would show that it is needed. It does not rest until this is dropped.
#[derive(Debug)]
pub(crate) struct SidecarInUse(Arc<AtomicUsize>);

impl Drop for SidecarInUse {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl RestState {
    pub(crate) fn running() -> Self {
        Self {
            resting: Arc::new(watch::Sender::new(false)),
            wake: Arc::new(Notify::new()),
            in_use: Arc::default(),
            needed_until: Arc::default(),
        }
    }

    pub(crate) fn use_sidecar(&self) -> SidecarInUse {
        self.in_use.fetch_add(1, Ordering::SeqCst);
        SidecarInUse(self.in_use.clone())
    }

    /// Keeps the sidecar from resting for `time` from now: someone who reads
    /// it with one short call after another is about to call again.
    pub(crate) fn need_for(&self, time: Duration) {
        *self
            .needed_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + time);
    }

    pub(crate) fn is_in_use(&self) -> bool {
        let needed_until = *self
            .needed_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.in_use.load(Ordering::SeqCst) > 0
            || needed_until.is_some_and(|until| Instant::now() < until)
    }

    /// True from just before the sidecar is stopped until it answers again.
    pub(crate) fn is_resting(&self) -> bool {
        *self.resting.borrow()
    }

    /// Forgets a wake asked for by an earlier rest, then starts this one.
    pub(crate) fn begin(&self) {
        while futures_util::FutureExt::now_or_never(self.wake.notified()).is_some() {}
        self.resting.send_replace(true);
    }

    pub(crate) fn end(&self) {
        self.resting.send_replace(false);
    }

    /// Resolves when a caller in this process needs the sidecar.
    pub(crate) async fn wake_requested(&self) {
        self.wake.notified().await;
    }

    /// Returns at once while the sidecar runs; otherwise asks for it and waits.
    /// False when it did not come back in time.
    pub(crate) async fn awake(&self) -> bool {
        let mut resting = self.resting.subscribe();
        if !*resting.borrow_and_update() {
            return true;
        }
        self.wake.notify_one();
        let woken = async { resting.wait_for(|resting| !resting).await.is_ok() };
        tokio::time::timeout(WAKE_WAIT, woken)
            .await
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_caller_asks_for_a_resting_sidecar_and_waits_until_it_runs() {
        let state = RestState::running();
        assert!(state.awake().await, "a running sidecar is not waited for");

        state.begin();
        let caller = tokio::spawn({
            let state = state.clone();
            async move { state.awake().await }
        });
        tokio::time::timeout(Duration::from_secs(5), state.wake_requested())
            .await
            .expect("the caller asked");
        assert!(!caller.is_finished(), "the caller waits for the sidecar");
        state.end();
        assert!(caller.await.unwrap());
    }

    #[tokio::test]
    async fn a_wake_from_an_earlier_rest_does_not_end_the_next_one() {
        let state = RestState::running();
        state.begin();
        assert!(!futures_util::FutureExt::now_or_never(state.awake()).is_some());
        state.end();
        state.begin();
        let early = tokio::time::timeout(Duration::from_millis(50), state.wake_requested()).await;
        assert!(early.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_reader_that_calls_again_and_again_keeps_the_sidecar_in_use() {
        let state = RestState::running();
        assert!(!state.is_in_use());
        state.need_for(Duration::from_secs(20));
        tokio::time::advance(Duration::from_secs(19)).await;
        assert!(state.is_in_use());
        state.need_for(Duration::from_secs(20));
        tokio::time::advance(Duration::from_secs(19)).await;
        assert!(state.is_in_use(), "a later read counts from its own time");
        tokio::time::advance(Duration::from_secs(2)).await;
        assert!(!state.is_in_use());
    }
}

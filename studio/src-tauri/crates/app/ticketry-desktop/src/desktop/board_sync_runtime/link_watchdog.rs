//! Restart a Board link whose loop stopped turning.
//!
//! One loop accepts peers, checks membership and starts syncs. If any step it
//! waits for never finishes, the Mac silently stops answering every other Mac
//! while the rest of Ticketry keeps working. The loop names each step here, so
//! an overrun ends that link, is logged with the step, and a new link starts.

use std::{future::Future, io, sync::Mutex, time::Duration};

use tokio::time::{sleep_until, timeout, Instant};

/// Far above any healthy step: the loop turns at least every few seconds, and
/// a busy database gives up sooner than this.
#[cfg(not(test))]
const STALL_LIMIT: Duration = Duration::from_secs(60);
/// Longer than one idle wait of the loop, so only a stuck step reaches it.
#[cfg(test)]
const STALL_LIMIT: Duration = Duration::from_secs(7);

/// One dial or accepted connection may hold a pending slot this long. Its
/// stages have shorter limits of their own; this one keeps a stage without a
/// limit from using up the slots for good.
pub(super) const PENDING_LINK_LIMIT: Duration = Duration::from_secs(600);

pub(super) struct LinkWatchdog {
    step: Mutex<(&'static str, Instant)>,
}

impl LinkWatchdog {
    pub(super) fn new() -> Self {
        Self {
            step: Mutex::new(("start", Instant::now())),
        }
    }

    /// The link is alive and about to do `step`.
    pub(super) fn enter(&self, step: &'static str) {
        *self.step.lock().expect("Board link step lock poisoned") = (step, Instant::now());
    }

    /// Run the link until it ends. On a stall, drop it with every socket and
    /// task it owns and return the step that never finished.
    pub(super) async fn watch(&self, link: impl Future<Output = ()>) -> Result<(), &'static str> {
        self.watch_for(STALL_LIMIT, link).await
    }

    async fn watch_for(
        &self,
        limit: Duration,
        link: impl Future<Output = ()>,
    ) -> Result<(), &'static str> {
        self.enter("start");
        let stalled = async {
            loop {
                let (step, entered) = *self.step.lock().expect("Board link step lock poisoned");
                let due = entered + limit;
                if Instant::now() >= due {
                    return step;
                }
                sleep_until(due).await;
            }
        };
        tokio::select! {
            biased;
            () = link => Ok(()),
            step = stalled => Err(step),
        }
    }
}

/// Bound one pending connection so its slot always comes back.
pub(super) async fn bounded<T>(
    limit: Duration,
    connection: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    timeout(limit, connection).await.unwrap_or_else(|_| {
        record("board-link.connection-timed-out", serde_json::json!({}));
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Board connection did not finish",
        ))
    })
}

pub(super) fn record_stall(step: &str) {
    record("board-link.restarted", serde_json::json!({ "stalledAt": step }));
}

/// A link that keeps dropping looks like an unreachable Mac, so say why.
pub(super) fn record_sync_end(peer: &str, reason: &str) {
    record(
        "board-link.sync-ended",
        serde_json::json!({ "peer": peer, "reason": reason }),
    );
}

fn record(event: &str, details: serde_json::Value) {
    eprintln!("Ticketry {event}: {details}");
    let log = ticketry_diagnostics::process_file_log();
    if log.is_enabled() {
        let _ = log.record("backend", "error", event, details);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;
    use tokio::time::sleep;

    const LIMIT: Duration = Duration::from_millis(200);

    #[tokio::test]
    async fn a_step_that_never_finishes_ends_the_link_and_is_named() {
        let watchdog = LinkWatchdog::new();
        let link = async {
            watchdog.enter("read the roster");
            pending().await
        };
        assert_eq!(
            watchdog.watch_for(LIMIT, link).await,
            Err("read the roster")
        );
    }

    #[tokio::test]
    async fn a_link_that_keeps_turning_outlives_the_limit() {
        let watchdog = LinkWatchdog::new();
        let link = async {
            for _ in 0..10 {
                watchdog.enter("wait");
                sleep(LIMIT / 5).await;
            }
        };
        assert_eq!(watchdog.watch_for(LIMIT, link).await, Ok(()));
    }

    #[tokio::test]
    async fn a_stuck_connection_gives_its_slot_back() {
        let stuck = bounded(LIMIT, pending::<io::Result<()>>()).await;
        assert_eq!(stuck.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}

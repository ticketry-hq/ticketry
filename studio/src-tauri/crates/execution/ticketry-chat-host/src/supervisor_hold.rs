//! Holds the supervisor off while an install replaces its version folder (D-37).
//!
//! While any [`SupervisorHold`] is alive the run loop starts no bring-up,
//! probe or Retry, and a loop blocked waiting for a Retry stays blocked.
//! Dropping the last hold wakes the loop; the desktop then calls `restart()`.

use std::sync::Arc;

use tokio::sync::watch;

/// One hold on a supervisor; released when dropped.
#[derive(Debug)]
pub struct SupervisorHold {
    count: Arc<watch::Sender<usize>>,
}

impl Drop for SupervisorHold {
    fn drop(&mut self) {
        self.count.send_modify(|count| *count -= 1);
    }
}

/// The supervisor's count of live holds.
#[derive(Clone, Debug)]
pub(crate) struct HoldGate {
    count: Arc<watch::Sender<usize>>,
}

impl HoldGate {
    pub(crate) fn new() -> Self {
        Self { count: Arc::new(watch::Sender::new(0)) }
    }

    pub(crate) fn hold(&self) -> SupervisorHold {
        self.count.send_modify(|count| *count += 1);
        SupervisorHold { count: self.count.clone() }
    }

    pub(crate) fn held(&self) -> bool {
        *self.count.borrow() > 0
    }

    /// Resolves once no hold is alive.
    pub(crate) async fn released(&self) {
        let mut count = self.count.subscribe();
        let _ = count.wait_for(|count| *count == 0).await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn the_gate_opens_when_the_last_hold_drops() {
        let gate = HoldGate::new();
        assert!(!gate.held());
        let (first, second) = (gate.hold(), gate.hold());
        assert!(gate.held());
        drop(first);
        assert!(gate.held());
        let waiting = tokio::spawn({
            let gate = gate.clone();
            async move { gate.released().await }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!waiting.is_finished());
        drop(second);
        tokio::time::timeout(Duration::from_secs(1), waiting).await.unwrap().unwrap();
        assert!(!gate.held());
    }
}

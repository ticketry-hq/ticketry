//! Holds the supervisor off while an install replaces its version folder (D-37).
//!
//! While any [`SupervisorHold`] is alive the run loop starts no bring-up,
//! probe or Retry, and a loop blocked waiting for a Retry stays blocked.
//! Dropping the last hold wakes the loop; the desktop then calls `restart()`.
//! Retries sent while held, or with the release, ask for the bring-up the
//! release starts, so they are absorbed rather than left to cancel it.

use std::sync::Arc;

use tokio::sync::mpsc::{self, error::TryRecvError};
use tokio::sync::watch;

use crate::host_health::Control;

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

/// Waits while a hold is alive, absorbing Retries. False on shutdown.
pub(crate) async fn wait_while_held(
    holds: &HoldGate,
    control: &mut mpsc::UnboundedReceiver<Control>,
) -> bool {
    if !holds.held() {
        return true;
    }
    while holds.held() {
        tokio::select! {
            () = holds.released() => {}
            command = control.recv() => match command {
                Some(Control::Restart) => {}
                Some(Control::Shutdown) | None => return false,
            },
        }
    }
    loop {
        match control.try_recv() {
            Ok(Control::Restart) => {}
            Ok(Control::Shutdown) | Err(TryRecvError::Disconnected) => return false,
            Err(TryRecvError::Empty) => return true,
        }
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

    /// A loop already waiting on `gate`, as the supervisor's is.
    async fn waiting_loop(
        gate: &HoldGate,
        mut commands: mpsc::UnboundedReceiver<Control>,
    ) -> tokio::task::JoinHandle<(bool, mpsc::UnboundedReceiver<Control>)> {
        let gate = gate.clone();
        let waiting = tokio::spawn(async move {
            let carry_on = wait_while_held(&gate, &mut commands).await;
            (carry_on, commands)
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!waiting.is_finished());
        waiting
    }

    #[tokio::test]
    async fn retries_sent_while_held_or_with_the_release_are_absorbed() {
        let gate = HoldGate::new();
        let (control, commands) = mpsc::unbounded_channel();
        let hold = gate.hold();
        let waiting = waiting_loop(&gate, commands).await;
        control.send(Control::Restart).unwrap();
        drop(hold);
        control.send(Control::Restart).unwrap();
        let (carry_on, mut commands) = waiting.await.unwrap();
        assert!(carry_on);
        assert!(commands.try_recv().is_err(), "a Retry was left to cancel the bring-up");
    }

    #[tokio::test]
    async fn a_shutdown_sent_with_the_release_stops_the_loop() {
        let gate = HoldGate::new();
        let (control, commands) = mpsc::unbounded_channel();
        let hold = gate.hold();
        let waiting = waiting_loop(&gate, commands).await;
        drop(hold);
        control.send(Control::Restart).unwrap();
        control.send(Control::Shutdown).unwrap();
        assert!(!waiting.await.unwrap().0);
    }
}

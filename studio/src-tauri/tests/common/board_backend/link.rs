use tokio::io::{copy_bidirectional, duplex, DuplexStream};
use tokio::task::JoinHandle;

/// A revocable, two-way byte transport. Each restore creates fresh endpoints,
/// as a real reconnection would.
#[derive(Default)]
pub struct BoardLink {
    bridge: Option<JoinHandle<()>>,
}

impl BoardLink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn restore(&mut self) -> (DuplexStream, DuplexStream) {
        assert!(self.bridge.is_none(), "cut the active board link first");
        let (left, mut relay_left) = duplex(4096);
        let (right, mut relay_right) = duplex(4096);
        self.bridge = Some(tokio::spawn(async move {
            // The stream endpoints report shutdown and I/O errors directly
            // to their owners.
            let _ = copy_bidirectional(&mut relay_left, &mut relay_right).await;
        }));
        (left, right)
    }

    pub async fn cut(&mut self) {
        if let Some(bridge) = self.bridge.take() {
            bridge.abort();
            let _ = bridge.await;
        }
    }
}

impl Drop for BoardLink {
    fn drop(&mut self) {
        if let Some(bridge) = &self.bridge {
            bridge.abort();
        }
    }
}

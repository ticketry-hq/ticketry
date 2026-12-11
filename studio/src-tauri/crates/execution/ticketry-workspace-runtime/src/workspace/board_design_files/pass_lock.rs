//! One reconcile pass at a time for each Board Mac.
//!
//! The folder watcher and every Board link round start passes independently.
//! Two overlapping passes over the same design roots could each materialize
//! a file the other is reading, so passes for one Board Mac queue here.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

use tokio::sync::{Mutex as PassMutex, OwnedMutexGuard};

static PASSES: LazyLock<Mutex<HashMap<String, Arc<PassMutex<()>>>>> =
    LazyLock::new(Default::default);

/// Wait until no other pass for `board_mac_id` is running.
pub(super) async fn hold(board_mac_id: &str) -> OwnedMutexGuard<()> {
    let lock = PASSES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(board_mac_id.to_owned())
        .or_default()
        .clone();
    lock.lock_owned().await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn passes_for_one_board_mac_queue_and_other_macs_do_not_wait() {
        let first = hold("pass-lock-test-mac").await;
        let queued = tokio::spawn(async { hold("pass-lock-test-mac").await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!queued.is_finished());
        let other = tokio::time::timeout(Duration::from_secs(1), hold("pass-lock-other-mac"))
            .await
            .expect("another Board Mac's pass does not wait");
        drop(other);
        drop(first);
        tokio::time::timeout(Duration::from_secs(1), queued)
            .await
            .expect("the queued pass runs once the first ends")
            .unwrap();
    }
}

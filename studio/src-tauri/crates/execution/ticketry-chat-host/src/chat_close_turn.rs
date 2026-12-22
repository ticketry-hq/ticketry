//! Serializes an owed settle and explicit reopen of the same chat run.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

static TURNS: LazyLock<Mutex<HashMap<String, Weak<AsyncMutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) async fn take_turn(run_id: &str) -> OwnedMutexGuard<()> {
    let lock = {
        let mut turns = TURNS.lock().expect("chat close turn map poisoned");
        turns.retain(|_, lock| lock.strong_count() > 0);
        turns
            .get(run_id)
            .and_then(Weak::upgrade)
            .unwrap_or_else(|| {
                let lock = Arc::new(AsyncMutex::new(()));
                turns.insert(run_id.to_owned(), Arc::downgrade(&lock));
                lock
            })
    };
    lock.lock_owned().await
}

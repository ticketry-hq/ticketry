//! Fence human overrides against the final run-worktree integration effect.
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, Weak},
};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

/// Lock one work item's pipeline admission/effect boundary. Acquire this before
/// opening a database transaction. Execution holds it only for the final Git
/// effect and re-reads active ownership after acquiring it, so waiting checks
/// do not delay a human override. UUID spellings share one lock identity.
pub async fn lock_pipeline_work_item(issue_id: &str) -> OwnedMutexGuard<()> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Weak<AsyncMutex<()>>>>> =
        LazyLock::new(Mutex::default);
    let identity = uuid::Uuid::parse_str(issue_id)
        .map(|id| id.simple().to_string())
        .unwrap_or_else(|_| issue_id.to_owned());
    let lock = {
        let mut locks = LOCKS.lock().unwrap_or_else(|poison| poison.into_inner());
        locks.retain(|_, lock| lock.strong_count() > 0);
        match locks.get(&identity).and_then(Weak::upgrade) {
            Some(lock) => lock,
            None => {
                let lock = Arc::new(AsyncMutex::new(()));
                locks.insert(identity, Arc::downgrade(&lock));
                lock
            }
        }
    };
    lock.lock_owned().await
}

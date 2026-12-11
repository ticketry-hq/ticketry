//! Each pair of Macs keeps one sync link. Either side may dial, so both
//! directions can succeed at once; both Macs then keep the same connection.

use std::{collections::HashMap, future::Future};

use tokio::task::{AbortHandle, Id, JoinSet};

pub(super) struct ActiveLink {
    preferred: bool,
    task: AbortHandle,
}

impl ActiveLink {
    pub(super) fn abort(&self) {
        self.task.abort();
    }
}

/// Both ends prefer the connection the Mac with the smaller id dialled. The
/// other direction can still connect before both know the Board roster.
fn preferred(local: &str, peer: &str, dialed: bool) -> bool {
    (local < peer) == dialed
}

/// Start `sync` for a newly authenticated connection unless this Mac already
/// keeps the connection both ends prefer. A preferred connection replaces a
/// non-preferred one. A discarded `sync` is dropped unpolled, which closes
/// its stream. Returns whether the connection is now the active one.
pub(super) fn keep<T: Send + 'static>(
    active: &mut HashMap<String, ActiveLink>,
    syncing: &mut JoinSet<T>,
    local: &str,
    peer: &str,
    dialed: bool,
    sync: impl Future<Output = T> + Send + 'static,
) -> bool {
    let preferred = preferred(local, peer, dialed);
    if let Some(previous) = active.get(peer) {
        if previous.preferred || !preferred {
            return false;
        }
        previous.task.abort();
    }
    let task = syncing.spawn(sync);
    active.insert(peer.to_owned(), ActiveLink { preferred, task });
    true
}

/// The peer whose active link ran `task`. A replaced link's task ends after
/// its replacement starts and names no peer.
pub(super) fn ended(active: &HashMap<String, ActiveLink>, task: Id) -> Option<String> {
    active
        .iter()
        .find(|(_, link)| link.task.id() == task)
        .map(|(peer, _)| peer.clone())
}

#[cfg(test)]
#[path = "one_link_per_peer_tests.rs"]
mod tests;

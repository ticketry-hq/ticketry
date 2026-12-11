//! Wake local listeners after a Module folder choice commits, so work that
//! depends on the folder (such as shared design files) starts at once rather
//! than on its next poll.

use std::sync::LazyLock;

static CHANGES: LazyLock<tokio::sync::watch::Sender<()>> =
    LazyLock::new(|| tokio::sync::watch::channel(()).0);

/// Called only after a folder choice has committed.
pub(crate) fn notify() {
    CHANGES.send_replace(());
}

/// A receiver that wakes once for each committed Module folder choice.
pub fn watch_module_folder_changes() -> tokio::sync::watch::Receiver<()> {
    CHANGES.subscribe()
}

/// Notifies after the restricted write that chose the folder commits.
pub(crate) struct FolderChosen;

impl seaolim::WritePermit for FolderChosen {
    fn committed(self: Box<Self>) {
        notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_committed_choice_wakes_each_listener() {
        let mut listener = watch_module_folder_changes();
        assert!(!listener.has_changed().unwrap());
        notify();
        tokio::time::timeout(std::time::Duration::from_secs(1), listener.changed())
            .await
            .unwrap()
            .unwrap();
    }
}

//! Automatic recovery of a chat refused for a remote version mismatch.
//!
//! The other Mac's T3 Code updates by itself, and no event reports it. While
//! the mismatched selection is still the tab the person has open, this task
//! re-checks the owning Mac every [`RECHECK_INTERVAL`]: this Mac's own T3 Code
//! lists the link's addresses (an RPC call on this Mac, with this Mac's
//! sign-in) and the other Mac's public descriptor reports its protocol.
//! Nothing is paired and no credential goes to the other Mac. Once its
//! protocol matches the pin it selects the same run and counter again:
//! `board_chat::resolve` pairs, the view is mounted with the frame the page
//! placed, and the route guard shows it and reports Live. The page sends
//! nothing. A deselect, a newer selection, a close or a page load ends the
//! task at its next check.

use std::future::Future;
use std::sync::MutexGuard;
use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime};

use super::remote_chat_unavailable::show_unavailable;
use super::route_guard::emit_state;
use super::select_view::select_for;
use super::state::AgentChatState;
use super::views::{ChatTabState, ChatViews};
use crate::desktop::board_chat::{self, RemoteVersionCheck};

/// How often a waiting tab re-reads the owning Mac's descriptor. Short in
/// tests, so the app-level tests run the real task without a 5 s wait.
const RECHECK_INTERVAL: Duration = if cfg!(test) {
    Duration::from_millis(40)
} else {
    Duration::from_secs(5)
};

/// What the recovery loop needs from the app; tests supply a fake.
pub(super) trait RecoveryHost {
    fn views(&self) -> MutexGuard<'_, ChatViews>;
    fn check(&self, run_id: &str) -> impl Future<Output = RemoteVersionCheck> + Send;
    /// Selects `run_id` again for `counter` on behalf of recovery `generation`.
    fn mount(&self, run_id: &str, counter: u64, generation: u64)
        -> impl Future<Output = ()> + Send;
    fn emit(&self, run_id: &str, counter: u64, state: ChatTabState);
}

pub(super) fn start<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    counter: u64,
    generation: u64,
    shown: ChatTabState,
) {
    let host = AppRecovery { app: app.clone() };
    let run_id = run_id.to_owned();
    tauri::async_runtime::spawn(async move {
        recover(&host, &run_id, counter, generation, shown, RECHECK_INTERVAL).await;
    });
}

/// Waits, re-checks and mounts. Returns once the selection is no longer this
/// recovery's or once it has asked for the mount.
pub(super) async fn recover(
    host: &impl RecoveryHost,
    run_id: &str,
    counter: u64,
    generation: u64,
    mut shown: ChatTabState,
    interval: Duration,
) {
    loop {
        tokio::time::sleep(interval).await;
        let waiting = host.views().recovery_matches(run_id, counter, generation);
        if !waiting {
            return;
        }
        match host.check(run_id).await {
            RemoteVersionCheck::Compatible => {
                host.mount(run_id, counter, generation).await;
                return;
            }
            RemoteVersionCheck::Mismatch if shown != ChatTabState::RemoteVersionMismatch => {
                shown = ChatTabState::RemoteVersionMismatch;
                let changed = host
                    .views()
                    .recovery_report(run_id, counter, generation, shown);
                if changed {
                    host.emit(run_id, counter, shown);
                }
            }
            RemoteVersionCheck::Mismatch | RemoteVersionCheck::Unknown => {}
        }
    }
}

struct AppRecovery<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> RecoveryHost for AppRecovery<R> {
    fn views(&self) -> MutexGuard<'_, ChatViews> {
        self.app.state::<AgentChatState>().inner().views()
    }

    fn check(&self, run_id: &str) -> impl Future<Output = RemoteVersionCheck> + Send {
        let app = self.app.clone();
        let run_id = run_id.to_owned();
        async move { board_chat::check_version(&app, &run_id).await }
    }

    fn mount(
        &self,
        run_id: &str,
        counter: u64,
        generation: u64,
    ) -> impl Future<Output = ()> + Send {
        let app = self.app.clone();
        let run_id = run_id.to_owned();
        async move {
            if let Err(error) = select_for(&app, &run_id, counter, Some(generation)).await {
                eprintln!("[agent-chat] remote chat recovery could not mount: {error}");
                // The loop has ended: offer Retry rather than leave the
                // mismatch on screen for a Mac that is now compatible.
                let state = app.state::<AgentChatState>();
                let owned = {
                    let views = state.views();
                    views.recovery_matches(&run_id, counter, generation)
                        || views
                            .selected()
                            .is_some_and(|s| s.run_id == run_id && s.counter == counter)
                };
                if owned {
                    let unreachable = ChatTabState::HostUnreachable;
                    show_unavailable(&app, &state, &run_id, counter, unreachable, None);
                }
            }
        }
    }

    fn emit(&self, run_id: &str, counter: u64, state: ChatTabState) {
        emit_state(&self.app, run_id, counter, state);
    }
}

#[cfg(test)]
#[path = "remote_version_recovery_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "remote_chat_app_tests.rs"]
mod app_tests;

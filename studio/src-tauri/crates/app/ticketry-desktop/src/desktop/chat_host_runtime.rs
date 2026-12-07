//! The supervised T3 chat host: started once after MCP, stopped on shutdown,
//! its status relayed on its own event.
//!
//! Compiled only with the `agent-chat-dev` build switch. Nothing here touches
//! Studio's service health and startup never waits on the sidecar: a host that
//! cannot start reports its own status and leaves the rest of Ticketry ready.
//! Shutdown stops supervision and revokes the session but leaves the sidecar
//! running, so the next launch adopts it.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{Emitter, Manager};
use ticketry_chat_host::{
    ChatHostConfig, ChatHostStatus, ChatHostStatusReason, ChatHostSupervisor,
};
use ticketry_data_directory::DataDirectoryGuard;
use tokio::sync::watch;

use super::service_state::{DesktopServiceState, USER_NOTICE_EVENT};
use super::user_notices::{UserNotice, UserNoticeSeverity};
use crate::agent_chat::AgentChatState;

pub(crate) const CHAT_HOST_STATUS_EVENT: &str = "chat-host-status";

/// Starts the supervisor when `TICKETRY_T3_EXECUTABLE` configures one and this
/// process owns `data_directory`. Returns `None` (chat host off) otherwise.
pub(crate) fn start_chat_host(
    application: &tauri::AppHandle,
    ownership: &DataDirectoryGuard,
    data_directory: &Path,
) -> Option<Arc<ChatHostSupervisor>> {
    let config = match ChatHostConfig::from_environment(data_directory) {
        Ok(Some(config)) => config,
        Ok(None) => return None,
        Err(error) => {
            eprintln!("[chat-host] not started: {error}");
            return None;
        }
    };
    let config = super::chat_launch_runtime::with_run_store(application, config);
    // No chat view could use it (for example before macOS 14): no sidecar.
    if !application.state::<AgentChatState>().uses_supervised_host() {
        return None;
    }
    if let Err(error) = owns_directory(ownership, data_directory) {
        eprintln!("[chat-host] not started: {error}");
        return None;
    }
    let state = application.state::<DesktopServiceState>();
    if state.stopping.load(Ordering::Acquire) {
        return None;
    }
    let mut slot = state.chat_host.lock().expect("chat host lock poisoned");
    if let Some(running) = slot.as_ref() {
        return Some(running.clone());
    }
    let supervisor = tauri::async_runtime::block_on(async { ChatHostSupervisor::start(config) });
    *slot = Some(supervisor.clone());
    drop(slot);
    application
        .state::<AgentChatState>()
        .attach_supervisor(supervisor.clone());
    let handle = application.clone();
    tauri::async_runtime::spawn(relay(supervisor.subscribe_status(), move |status| {
        publish(&handle, status);
    }));
    eprintln!("[chat-host] supervisor started");
    Some(supervisor)
}

/// Why Retry did nothing.
pub(crate) const NO_CHAT_HOST: &str = "no supervised chat host is running";

/// Retry: asks the running supervisor to bring the host up again now. The
/// supervisor stops an owned sidecar first, and over a version mismatch
/// replaces the server in this profile's T3 home once verified as its own.
pub(crate) fn restart_chat_host(state: &DesktopServiceState) -> Result<(), String> {
    let supervisor = state
        .chat_host
        .lock()
        .expect("chat host lock poisoned")
        .clone()
        .ok_or_else(|| NO_CHAT_HOST.to_owned())?;
    supervisor.restart();
    Ok(())
}

/// Stops supervision; the sidecar keeps running for the next launch to adopt.
pub(crate) fn stop_chat_host(state: &DesktopServiceState) {
    let watcher = state
        .chat_watcher
        .lock()
        .expect("chat watcher lock poisoned")
        .take();
    if let Some(watcher) = watcher {
        tauri::async_runtime::block_on(watcher.shutdown());
    }
    let supervisor = state
        .chat_host
        .lock()
        .expect("chat host lock poisoned")
        .take();
    if let Some(supervisor) = supervisor {
        tauri::async_runtime::block_on(supervisor.shutdown());
    }
}

/// The host runs under the owned data directory and nowhere else.
fn owns_directory(ownership: &DataDirectoryGuard, data_directory: &Path) -> Result<(), String> {
    let owned = ownership
        .lock_path()
        .parent()
        .ok_or("data-directory ownership has no directory")?;
    let canonical = |path: &Path| {
        path.canonicalize()
            .map_err(|error| format!("could not verify ownership of {}: {error}", path.display()))
    };
    if canonical(data_directory)? != canonical(owned)? {
        return Err("the chat host requires ownership of the selected data directory".to_owned());
    }
    Ok(())
}

/// Calls `emit` with the current status and every later change until the
/// supervisor is gone.
async fn relay(mut status: watch::Receiver<ChatHostStatus>, mut emit: impl FnMut(&ChatHostStatus)) {
    loop {
        emit(&status.borrow_and_update().clone());
        if status.changed().await.is_err() {
            return;
        }
    }
}

fn publish(application: &tauri::AppHandle, status: &ChatHostStatus) {
    let _ = application.emit(CHAT_HOST_STATUS_EVENT, status);
    if let Some(notice) = notice_for(status) {
        let state = application.state::<DesktopServiceState>();
        if state.retain_notice(notice.clone()) {
            let _ = application.emit(USER_NOTICE_EVENT, notice);
        }
    }
}

/// Only states the user must act on outside Ticketry get a one-off notice;
/// everything else shows on the chat tab.
fn notice_for(status: &ChatHostStatus) -> Option<UserNotice> {
    let (id, message) = match status {
        ChatHostStatus::VersionMismatch { found, expected } => (
            "chat-host-version-mismatch",
            format!(
                "A T3 Code server {found} is running for this profile; Ticketry needs {expected}. Chat is unavailable until that server stops."
            ),
        ),
        ChatHostStatus::Failed(ChatHostStatusReason::ManagedPolicy) => (
            "chat-host-managed-policy",
            "A managed T3 Code policy on this Mac stops Ticketry from starting its chat host. Chat is unavailable.".to_owned(),
        ),
        _ => return None,
    };
    Some(UserNotice {
        id: id.to_owned(),
        severity: UserNoticeSeverity::Warning,
        title: "Chat unavailable".to_owned(),
        message,
        acknowledgement_label: "Understood".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_a_version_mismatch_or_managed_policy_raises_a_notice() {
        let mismatch = ChatHostStatus::VersionMismatch {
            found: "0.1.15".into(),
            expected: "0.1.14".into(),
        };
        let notice = notice_for(&mismatch).expect("mismatch notice");
        assert_eq!(notice.id, "chat-host-version-mismatch");
        assert!(notice.message.contains("0.1.15") && notice.message.contains("0.1.14"));
        assert!(notice_for(&ChatHostStatus::Failed(ChatHostStatusReason::ManagedPolicy)).is_some());
        for quiet in [
            ChatHostStatus::Off,
            ChatHostStatus::Starting,
            ChatHostStatus::Ready,
            ChatHostStatus::Unreachable,
            ChatHostStatus::Failed(ChatHostStatusReason::GaveUp),
            ChatHostStatus::Failed(ChatHostStatusReason::HomeInUse),
            ChatHostStatus::Failed(ChatHostStatusReason::SignInRefused),
            ChatHostStatus::Failed(ChatHostStatusReason::SpawnFailed),
            ChatHostStatus::Failed(ChatHostStatusReason::SettingsRefused),
        ] {
            assert!(notice_for(&quiet).is_none(), "{quiet:?}");
        }
        assert_eq!(CHAT_HOST_STATUS_EVENT, "chat-host-status");
    }

    #[test]
    fn the_host_needs_the_owned_directory() {
        let owned = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let guard = DataDirectoryGuard::acquire(owned.path()).unwrap();
        assert!(owns_directory(&guard, owned.path()).is_ok());
        assert!(owns_directory(&guard, other.path()).is_err());
        guard.release().unwrap();
    }

    /// A sidecar that never starts gives up on its own status channel.
    #[tokio::test]
    async fn a_failing_executable_reports_through_the_relay_only() {
        let data = tempfile::tempdir().unwrap();
        let config = ChatHostConfig::new("/usr/bin/false".into(), 47399, data.path()).unwrap();
        let supervisor = ChatHostSupervisor::start(config);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let relayed = tokio::spawn(relay(supervisor.subscribe_status(), move |status| {
            sink.lock().unwrap().push(status.clone());
        }));
        let gave_up = ChatHostStatus::Failed(ChatHostStatusReason::GaveUp);
        let mut status = supervisor.subscribe_status();
        tokio::time::timeout(Duration::from_secs(30), status.wait_for(|s| *s == gave_up))
            .await
            .expect("gave up")
            .unwrap();
        supervisor.shutdown().await;
        drop(supervisor);
        drop(status);
        tokio::time::timeout(Duration::from_secs(5), relayed)
            .await
            .expect("the relay ends with the supervisor")
            .unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.first(), Some(&ChatHostStatus::Starting));
        assert_eq!(seen.last(), Some(&gave_up));
    }

    #[test]
    fn retry_without_a_supervisor_is_refused() {
        let state = DesktopServiceState::new();
        assert_eq!(restart_chat_host(&state), Err(NO_CHAT_HOST.to_owned()));
    }

    /// Retry reaches the running supervisor and clears its give-up.
    #[tokio::test]
    async fn retry_restarts_the_running_supervisor() {
        let data = tempfile::tempdir().unwrap();
        let config = ChatHostConfig::new("/usr/bin/false".into(), 47398, data.path()).unwrap();
        let supervisor = ChatHostSupervisor::start(config);
        let gave_up = ChatHostStatus::Failed(ChatHostStatusReason::GaveUp);
        let mut status = supervisor.subscribe_status();
        tokio::time::timeout(Duration::from_secs(30), status.wait_for(|s| *s == gave_up))
            .await
            .expect("gave up")
            .unwrap();
        let state = DesktopServiceState::new();
        *state.chat_host.lock().unwrap() = Some(supervisor.clone());
        status.borrow_and_update();
        assert_eq!(restart_chat_host(&state), Ok(()));
        tokio::time::timeout(Duration::from_secs(5), status.wait_for(|s| *s != gave_up))
            .await
            .expect("Retry left the give-up")
            .unwrap();
        supervisor.shutdown().await;
    }
}

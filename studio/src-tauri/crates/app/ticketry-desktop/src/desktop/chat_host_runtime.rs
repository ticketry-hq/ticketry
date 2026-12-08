//! The supervised T3 chat host: started once after MCP (or when an install
//! completes), stopped on shutdown, its status relayed on its own event.
//!
//! Compiled only with the `agent-chat` build switch. Nothing here touches
//! Studio's service health and startup never waits on the sidecar: a host that
//! cannot start reports its own status and leaves the rest of Ticketry ready.
//! Shutdown stops supervision and revokes the session but leaves the sidecar
//! running, so the next launch adopts it.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{Emitter, Manager};
use ticketry_chat_host::{
    ChatHostConfig, ChatHostExecutable, ChatHostStatus, ChatHostStatusReason, ChatHostSupervisor,
};
use ticketry_data_directory::DataDirectoryGuard;
use tokio::sync::watch;

use super::service_state::{DesktopServiceState, USER_NOTICE_EVENT};
use super::user_notices::{UserNotice, UserNoticeSeverity};
use crate::agent_chat::{data_store_supported, AgentChatState};

pub(crate) const CHAT_HOST_STATUS_EVENT: &str = "chat-host-status";

/// Why startup left this launch without a supervised chat host. The Phone
/// section reads it, since no status event follows in these cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChatHostAbsence {
    NeedsMacOS14,
    NotConfigured,
    ConfigInvalid,
    DataDirNotOwned,
    Stopping,
}

impl ChatHostAbsence {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::NeedsMacOS14 => "needsMacOS14",
            Self::NotConfigured => "notConfigured",
            Self::ConfigInvalid => "configInvalid",
            Self::DataDirNotOwned => "dataDirNotOwned",
            Self::Stopping => "stopping",
        }
    }
}

/// The start-up step that returned no host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartStep {
    NoExecutable,
    ConfigError,
    NoChatView,
    NotOwner,
    Stopping,
}

/// Before macOS 14 no chat view can exist, whatever else failed.
fn absence_reason(step: StartStep, data_store_supported: bool) -> ChatHostAbsence {
    if !data_store_supported {
        return ChatHostAbsence::NeedsMacOS14;
    }
    match step {
        StartStep::NoExecutable => ChatHostAbsence::NotConfigured,
        StartStep::ConfigError => ChatHostAbsence::ConfigInvalid,
        StartStep::NoChatView => ChatHostAbsence::NeedsMacOS14,
        StartStep::NotOwner => ChatHostAbsence::DataDirNotOwned,
        StartStep::Stopping => ChatHostAbsence::Stopping,
    }
}

fn record_absence(application: &tauri::AppHandle, step: StartStep) {
    let reason = absence_reason(step, data_store_supported());
    *application
        .state::<DesktopServiceState>()
        .chat_host_absence
        .lock()
        .expect("chat host absence lock poisoned") = Some(reason);
}

/// The recorded reason there is no chat host, or `notStarted` before startup
/// has decided.
pub(crate) fn chat_host_absence(state: &DesktopServiceState) -> &'static str {
    state
        .chat_host_absence
        .lock()
        .expect("chat host absence lock poisoned")
        .map_or("notStarted", ChatHostAbsence::code)
}

/// Starts the supervisor for an override or the installed release when this
/// process owns `data_directory`; the caller has passed the launch-time tree
/// check. Returns `None` (chat host off) otherwise, recording why: a
/// development file, an update needed or nothing installed is
/// `notConfigured`.
pub(crate) fn start_chat_host(
    application: &tauri::AppHandle,
    ownership: &DataDirectoryGuard,
    data_directory: &Path,
) -> Option<Arc<ChatHostSupervisor>> {
    // An attached launch never starts the built-in server (plan D11).
    if super::attached_chat_host::is_attached_launch(&application.state::<DesktopServiceState>()) {
        return None;
    }
    let source = ChatHostExecutable::resolve(data_directory);
    let config = match ChatHostConfig::for_executable(&source, data_directory) {
        Ok(Some(config)) => config,
        Ok(None) => {
            record_absence(application, StartStep::NoExecutable);
            return None;
        }
        Err(error) => {
            eprintln!("[chat-host] not started: {error}");
            record_absence(application, StartStep::ConfigError);
            return None;
        }
    };
    let config = super::chat_launch_runtime::with_run_store(application, config);
    // No chat view could use it (for example before macOS 14): no sidecar.
    if !application.state::<AgentChatState>().uses_supervised_host() {
        record_absence(application, StartStep::NoChatView);
        return None;
    }
    if let Err(error) = owns_directory(ownership, data_directory) {
        eprintln!("[chat-host] not started: {error}");
        record_absence(application, StartStep::NotOwner);
        return None;
    }
    let state = application.state::<DesktopServiceState>();
    if state.stopping.load(Ordering::Acquire) {
        record_absence(application, StartStep::Stopping);
        return None;
    }
    let mut slot = state.chat_host.lock().expect("chat host lock poisoned");
    if let Some(running) = slot.as_ref() {
        return Some(running.clone());
    }
    // Entered, not blocked on: an install completing calls this from a task.
    let supervisor = {
        let runtime = tauri::async_runtime::handle();
        let _context = runtime.inner().enter();
        ChatHostSupervisor::start(config)
    };
    *slot = Some(supervisor.clone());
    drop(slot);
    *state
        .chat_host_absence
        .lock()
        .expect("chat host absence lock poisoned") = None;
    application
        .state::<AgentChatState>()
        .attach_supervisor(supervisor.clone());
    super::chat_host_install_runtime::mark_damaged_on_executable_change(
        &state,
        supervisor.subscribe_status(),
    );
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
/// In an attached launch it is Check again: one poll of the user's server,
/// which is never restarted.
pub(crate) fn restart_chat_host(state: &DesktopServiceState) -> Result<(), String> {
    if super::attached_chat_host::check_attached_host(state) {
        return Ok(());
    }
    let supervisor = state
        .chat_host
        .lock()
        .expect("chat host lock poisoned")
        .clone()
        .ok_or_else(|| NO_CHAT_HOST.to_owned())?;
    supervisor.restart();
    Ok(())
}

/// How long quitting waits for a cancelled download to fsync its partial.
const INSTALL_CANCEL_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Cancels a running install (its partial kept), then stops supervision; the
/// sidecar keeps running for the next launch to adopt.
pub(crate) fn stop_chat_host(state: &DesktopServiceState) {
    if let Some(Ok(installer)) = state.chat_host_installer.get() {
        let cancelled = installer.cancel();
        tauri::async_runtime::block_on(async {
            let _ = tokio::time::timeout(INSTALL_CANCEL_WAIT, cancelled).await;
        });
    }
    let watcher = state
        .chat_watcher
        .lock()
        .expect("chat watcher lock poisoned")
        .take();
    if let Some(watcher) = watcher {
        tauri::async_runtime::block_on(watcher.shutdown());
    }
    super::attached_chat_host::stop_attached_chat_host(state);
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
pub(crate) fn owns_directory(
    ownership: &DataDirectoryGuard,
    data_directory: &Path,
) -> Result<(), String> {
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
pub(crate) async fn relay(
    mut status: watch::Receiver<ChatHostStatus>,
    mut emit: impl FnMut(&ChatHostStatus),
) {
    loop {
        emit(&status.borrow_and_update().clone());
        if status.changed().await.is_err() {
            return;
        }
    }
}

pub(crate) fn publish(application: &tauri::AppHandle, status: &ChatHostStatus) {
    publish_with(application, status, notice_for(status));
}

/// The attached launch's relay: the same event, with its own notices.
pub(crate) fn publish_attached(application: &tauri::AppHandle, status: &ChatHostStatus) {
    publish_with(application, status, attached_notice_for(status));
}

fn publish_with(
    application: &tauri::AppHandle,
    status: &ChatHostStatus,
    notice: Option<UserNotice>,
) {
    let _ = application.emit(CHAT_HOST_STATUS_EVENT, status);
    if let Some(notice) = notice {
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
    Some(chat_unavailable(id, message))
}

/// In an attached launch only the user's T3 Code speaking another protocol
/// raises a notice; the rest shows on the chat tab and in Settings.
fn attached_notice_for(status: &ChatHostStatus) -> Option<UserNotice> {
    let ChatHostStatus::VersionMismatch { found, expected } = status else {
        return None;
    };
    Some(chat_unavailable(
        "chat-host-attached-version-mismatch",
        format!(
            "This T3 Code version cannot run Ticketry chats yet (protocol {found}, needs {expected}). Update T3 Code, or choose the built-in server in Settings > Conversations."
        ),
    ))
}

fn chat_unavailable(id: &str, message: String) -> UserNotice {
    UserNotice {
        id: id.to_owned(),
        severity: UserNoticeSeverity::Warning,
        title: "Chat unavailable".to_owned(),
        message,
        acknowledgement_label: "Understood".to_owned(),
    }
}

#[cfg(test)]
#[path = "chat_host_runtime_tests.rs"]
mod tests;

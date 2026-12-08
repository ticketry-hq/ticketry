//! The pinned runtime's install status for the page (D-43): relayed on
//! `chat-host-install`, answered on request, and turned to `damaged` when the
//! host finds `t3` changed before a spawn (D-38).
//!
//! Startup creates the installer only where it may act; otherwise it records
//! the refusal every install command answers, in this order: unsupported
//! (before macOS 14), external (an override or the development file),
//! notOwned. Progress is rate-limited at its source, the installer, to four
//! updates a second; state changes are relayed at once. No notices.

use std::path::Path;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use ticketry_chat_host::{
    ChatHostExecutable, ChatHostInstallStatus, ChatHostInstaller, ChatHostStatus,
    ChatHostStatusReason, InstallRefusal,
};
use tokio::sync::watch;

use super::chat_host_startup::DesktopInstallSupervision;
use super::service_state::DesktopServiceState;
use crate::agent_chat::data_store_supported;

pub(crate) const CHAT_HOST_INSTALL_EVENT: &str = "chat-host-install";

/// Whether this launch may install, in the D-43 order.
pub(crate) fn install_availability(
    supported: bool,
    external: bool,
    owned: bool,
) -> Result<(), InstallRefusal> {
    if !supported {
        Err(InstallRefusal::Unsupported)
    } else if external {
        Err(InstallRefusal::External)
    } else if !owned {
        Err(InstallRefusal::NotOwned)
    } else {
        Ok(())
    }
}

/// Creates the installer, or records why there is none, and relays its
/// status. Called once at startup.
pub(crate) fn create_installer(
    application: &AppHandle,
    source: &ChatHostExecutable,
    data_directory: &Path,
    owned: bool,
) -> Option<Arc<ChatHostInstaller>> {
    let decided = install_availability(data_store_supported(), source.is_external(), owned).map(
        |()| {
            let supervision = Arc::new(DesktopInstallSupervision::new(application.clone()));
            let version = application.package_info().version.to_string();
            ChatHostInstaller::new(data_directory, &version, supervision)
        },
    );
    let installer = decided.as_ref().ok().cloned();
    let state = application.state::<DesktopServiceState>();
    if state.chat_host_installer.set(decided).is_err() {
        return None;
    }
    if let Some(installer) = &installer {
        let handle = application.clone();
        tauri::async_runtime::spawn(relay_install_status(installer.subscribe(), move |status| {
            let _ = handle.emit(CHAT_HOST_INSTALL_EVENT, status);
        }));
    }
    installer
}

/// The installer, or the refusal an install command answers. Before startup
/// has decided, `busy`.
pub(crate) fn installer(state: &DesktopServiceState) -> Result<Arc<ChatHostInstaller>, InstallRefusal> {
    state
        .chat_host_installer
        .get()
        .cloned()
        .unwrap_or(Err(InstallRefusal::Busy))
}

/// The status now; `checking` before startup has decided.
pub(crate) fn install_status(state: &DesktopServiceState) -> ChatHostInstallStatus {
    match state.chat_host_installer.get() {
        Some(Ok(installer)) => installer.status(),
        Some(Err(refusal)) => refused_status(*refusal),
        None => ChatHostInstallStatus::Checking,
    }
}

fn refused_status(refusal: InstallRefusal) -> ChatHostInstallStatus {
    match refusal {
        InstallRefusal::Unsupported => ChatHostInstallStatus::Unsupported,
        InstallRefusal::External => ChatHostInstallStatus::External,
        InstallRefusal::NotOwned => ChatHostInstallStatus::NotOwned,
        InstallRefusal::Busy => ChatHostInstallStatus::Checking,
        InstallRefusal::AttachedServer => ChatHostInstallStatus::Attached,
    }
}

/// Marks the install damaged whenever the host reports a changed `t3`.
/// Hooked where every supervisor's status relay starts.
pub(crate) fn mark_damaged_on_executable_change(
    state: &DesktopServiceState,
    host: watch::Receiver<ChatHostStatus>,
) {
    if let Some(Ok(installer)) = state.chat_host_installer.get() {
        tauri::async_runtime::spawn(mark_damaged_when_changed(installer.clone(), host));
    }
}

async fn mark_damaged_when_changed(
    installer: Arc<ChatHostInstaller>,
    mut host: watch::Receiver<ChatHostStatus>,
) {
    loop {
        let changed = *host.borrow_and_update()
            == ChatHostStatus::Failed(ChatHostStatusReason::ExecutableChanged);
        if changed {
            installer.mark_damaged();
        }
        if host.changed().await.is_err() {
            return;
        }
    }
}

/// Calls `emit` with the current status and every later change.
async fn relay_install_status(
    mut status: watch::Receiver<ChatHostInstallStatus>,
    mut emit: impl FnMut(&ChatHostInstallStatus),
) {
    loop {
        emit(&status.borrow_and_update().clone());
        if status.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use futures_util::future::BoxFuture;
    use ticketry_chat_host::InstallSupervision;

    use super::*;

    pub(crate) struct NoSupervision;

    impl InstallSupervision for NoSupervision {
        fn before_replace(&self) -> BoxFuture<'_, ()> {
            Box::pin(async {})
        }
        fn after_installed(&self) -> BoxFuture<'_, ()> {
            Box::pin(async {})
        }
        fn after_failed(&self) -> BoxFuture<'_, ()> {
            Box::pin(async {})
        }
    }

    #[test]
    fn refusals_come_in_the_d43_order() {
        assert_eq!(install_availability(false, true, false), Err(InstallRefusal::Unsupported));
        assert_eq!(install_availability(true, true, false), Err(InstallRefusal::External));
        assert_eq!(install_availability(true, false, false), Err(InstallRefusal::NotOwned));
        assert_eq!(install_availability(true, false, true), Ok(()));
    }

    #[test]
    fn an_undecided_or_refused_launch_reports_without_an_installer() {
        let state = DesktopServiceState::new();
        assert_eq!(install_status(&state), ChatHostInstallStatus::Checking);
        assert_eq!(installer(&state).err(), Some(InstallRefusal::Busy));
        let _ = state.chat_host_installer.set(Err(InstallRefusal::External));
        assert_eq!(install_status(&state), ChatHostInstallStatus::External);
        assert_eq!(installer(&state).err(), Some(InstallRefusal::External));
    }

    #[tokio::test]
    async fn executable_changed_on_the_host_channel_makes_the_install_damaged() {
        let data = tempfile::tempdir().unwrap();
        let installer = ChatHostInstaller::new(data.path(), "0.0.0-test", Arc::new(NoSupervision));
        let (host, receiver) = watch::channel(ChatHostStatus::Ready);
        let task = tokio::spawn(mark_damaged_when_changed(installer.clone(), receiver));
        host.send_replace(ChatHostStatus::Failed(ChatHostStatusReason::ExecutableChanged));
        let mut status = installer.subscribe();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            status.wait_for(|status| *status == ChatHostInstallStatus::Damaged),
        )
        .await
        .expect("damaged in time")
        .unwrap();
        drop(host);
        task.await.unwrap();
    }

    #[tokio::test]
    async fn the_relay_sends_the_current_status_then_each_change() {
        let (sender, receiver) = watch::channel(ChatHostInstallStatus::Checking);
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = seen.clone();
        let relay = tokio::spawn(relay_install_status(receiver, move |status| {
            recorded.lock().unwrap().push(status.clone());
        }));
        tokio::task::yield_now().await;
        sender.send_replace(ChatHostInstallStatus::Damaged);
        tokio::task::yield_now().await;
        drop(sender);
        relay.await.unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.first(), Some(&ChatHostInstallStatus::Checking));
        assert_eq!(seen.last(), Some(&ChatHostInstallStatus::Damaged));
    }
}

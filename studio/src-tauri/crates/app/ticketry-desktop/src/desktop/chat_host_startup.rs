//! Starts the supervised chat host, its watcher and chat launches from the
//! inputs saved at startup: at startup, after the launch-time tree check, or
//! once an install completes, without restarting Ticketry (D-37, D-41).
//!
//! Startup never waits here. An installed release is re-read against the pin
//! on a spawned task first; only a pass starts the host.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use sea_orm::DatabaseConnection;
use tauri::{AppHandle, Manager};
use ticketry_chat_host::{
    stop_recorded_chat_host, verify_installation_at_launch, ChatHostExecutable,
    ChatHostSupervisor, InstallSupervision, LaunchCheck, SupervisorHold, TicketRunAuthority,
};
use ticketry_launch::ChatHostSlot;

use super::chat_host_install_runtime::create_installer;
use super::chat_host_runtime::{owns_directory, start_chat_host};
use super::chat_launch_runtime::install_chat_launches;
use super::data_directory::DesktopDataDirectoryOwnership;
use super::service_state::DesktopServiceState;
use super::startup_trace::DesktopStartupTrace;

/// What starting the host needs, saved once at startup.
#[derive(Clone)]
pub(crate) struct ChatHostStartInputs {
    pub(crate) data_directory: PathBuf,
    pub(crate) database: DatabaseConnection,
    /// Built from the MCP runtime; `None` while MCP is down (Conversations only).
    pub(crate) ticket_authority: Option<TicketRunAuthority>,
    pub(crate) chat_host_slot: ChatHostSlot,
}

/// Startup: saves the inputs, creates the installer when this process owns
/// the data directory, then starts the host. An override starts at once; an
/// installed release only after its launch-time tree check passes.
pub(crate) fn begin_chat_host(application: &AppHandle, inputs: ChatHostStartInputs) {
    let state = application.state::<DesktopServiceState>();
    *state
        .chat_host_start
        .lock()
        .expect("chat host start lock poisoned") = Some(inputs.clone());
    let source = ChatHostExecutable::resolve(&inputs.data_directory);
    let owned = {
        let ownership = application.state::<DesktopDataDirectoryOwnership>();
        let guard = ownership.guard.lock().expect("data-directory lock poisoned");
        guard
            .as_ref()
            .is_some_and(|guard| owns_directory(guard, &inputs.data_directory).is_ok())
    };
    let installer = create_installer(application, &source, &inputs.data_directory, owned);
    match (source, installer) {
        (ChatHostExecutable::Installed { executable, .. }, Some(installer)) => {
            let application = application.clone();
            tauri::async_runtime::spawn(async move {
                let directory = inputs.data_directory.clone();
                let check = tauri::async_runtime::spawn_blocking(move || {
                    verify_installation_at_launch(&directory)
                })
                .await
                .unwrap_or_else(|_| LaunchCheck::Damaged("the launch check stopped".into()));
                installer.set_launch_check(&check);
                match check {
                    LaunchCheck::Installed(_) => {
                        start_chat_host_with_launches(&application, &inputs);
                    }
                    LaunchCheck::Damaged(why) => {
                        eprintln!("[chat-host] installed runtime is damaged: {why}");
                        stop_recorded_chat_host(&inputs.data_directory, &executable).await;
                    }
                }
            });
        }
        _ => {
            start_chat_host_with_launches(application, &inputs);
        }
    }
}

/// Starts the host when its source allows, then installs chat launches and
/// stores the watcher. A running supervisor is returned as is, and a slot
/// that already holds a host gets no second watcher.
pub(crate) fn start_chat_host_with_launches(
    application: &AppHandle,
    inputs: &ChatHostStartInputs,
) -> Option<Arc<ChatHostSupervisor>> {
    let supervisor = {
        let ownership = application.state::<DesktopDataDirectoryOwnership>();
        let guard = ownership.guard.lock().expect("data-directory lock poisoned");
        start_chat_host(application, guard.as_ref()?, &inputs.data_directory)?
    };
    application
        .state::<DesktopStartupTrace>()
        .record("chat-host-started");
    if let Some(watcher) = install_chat_launches(
        &supervisor,
        &inputs.chat_host_slot,
        inputs.database.clone(),
        inputs.ticket_authority.clone(),
    ) {
        *application
            .state::<DesktopServiceState>()
            .chat_watcher
            .lock()
            .expect("chat watcher lock poisoned") = Some(watcher);
    }
    Some(supervisor)
}

/// The desktop's side of an install: hold and stop before the version folder
/// is replaced, then restart or start the host once it is installed.
pub(crate) struct DesktopInstallSupervision {
    application: AppHandle,
    hold: HeldSupervisor,
}

impl DesktopInstallSupervision {
    pub(crate) fn new(application: AppHandle) -> Self {
        Self {
            application,
            hold: HeldSupervisor::default(),
        }
    }

    fn running(&self) -> Option<Arc<ChatHostSupervisor>> {
        self.application
            .state::<DesktopServiceState>()
            .chat_host
            .lock()
            .expect("chat host lock poisoned")
            .clone()
    }

    fn inputs(&self) -> Option<ChatHostStartInputs> {
        self.application
            .state::<DesktopServiceState>()
            .chat_host_start
            .lock()
            .expect("chat host start lock poisoned")
            .clone()
    }
}

impl InstallSupervision for DesktopInstallSupervision {
    fn before_replace(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.hold.take(self.running().as_deref());
            let Some(inputs) = self.inputs() else { return };
            if let ChatHostExecutable::Installed { executable, .. } =
                ChatHostExecutable::resolve(&inputs.data_directory)
            {
                stop_recorded_chat_host(&inputs.data_directory, &executable).await;
            }
        })
    }

    fn after_installed(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            match self.hold.release_into(self.running()) {
                AfterInstall::Restarted => {}
                AfterInstall::StartHost => {
                    if let Some(inputs) = self.inputs() {
                        start_chat_host_with_launches(&self.application, &inputs);
                    }
                }
            }
        })
    }
}

/// What `after_installed` did with the running supervisor.
#[derive(Debug, PartialEq, Eq)]
enum AfterInstall {
    Restarted,
    StartHost,
}

/// The one hold an install keeps on a running supervisor. Taking it again
/// keeps the first, so a reinstall whose download failed still holds.
#[derive(Default)]
struct HeldSupervisor(Mutex<Option<SupervisorHold>>);

impl HeldSupervisor {
    fn take(&self, running: Option<&ChatHostSupervisor>) {
        let mut hold = self.0.lock().expect("install hold lock poisoned");
        if hold.is_none() {
            *hold = running.map(ChatHostSupervisor::hold);
        }
    }

    #[cfg(test)]
    fn is_held(&self) -> bool {
        self.0.lock().expect("install hold lock poisoned").is_some()
    }

    /// Drops the hold, then restarts `running`, or says none runs.
    fn release_into(&self, running: Option<Arc<ChatHostSupervisor>>) -> AfterInstall {
        drop(self.0.lock().expect("install hold lock poisoned").take());
        match running {
            Some(supervisor) => {
                supervisor.restart();
                AfterInstall::Restarted
            }
            None => AfterInstall::StartHost,
        }
    }
}

#[cfg(test)]
#[path = "chat_host_startup_tests.rs"]
mod tests;

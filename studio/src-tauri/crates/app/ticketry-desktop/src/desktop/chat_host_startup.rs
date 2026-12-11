//! Starts the supervised chat host, its watcher and chat launches from the
//! inputs saved at startup: at startup, after the launch-time tree check, or
//! once an install completes, without restarting Ticketry (D-37, D-41).
//!
//! Startup never waits here. An installed release is re-read against the pin
//! on a spawned task first; only a pass starts the host. Until then the chat
//! slot says a host is expected, so startup reconciliation waits for it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use sea_orm::DatabaseConnection;
use tauri::{AppHandle, Manager};
use ticketry_chat_host::{
    ChatHostExecutable, ChatHostSupervisor, EnvironmentRouter, InstallSupervision, LaunchCheck,
    SupervisorHold, TicketRunAuthority, stop_recorded_chat_host, verify_installation_at_launch,
};
use ticketry_launch::ChatHostSlot;

use super::attached_chat_host::start_attached_chat_hosts;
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
    let chat = application.state::<crate::agent_chat::AgentChatState>();
    let launch = chat.launch();
    let _ = state.chat_launch_mode.set(launch.mode);
    let router = state
        .chat_router
        .get_or_init(|| EnvironmentRouter::new(inputs.database.clone()));
    if launch.overridden_by.is_some() {
        router.set_default(ticketry_chat_host::ServerMode::BuiltIn, None);
    } else if let Some(default) =
        ticketry_chat_host::read_chat_device_default(&inputs.data_directory)
    {
        router.set_default(default.mode, default.environment_id);
    }
    chat.attach_router(router.clone());
    start_attached_chat_hosts(application, &inputs);
    let source = ChatHostExecutable::resolve(&inputs.data_directory);
    let owned = {
        let ownership = application.state::<DesktopDataDirectoryOwnership>();
        let guard = ownership
            .guard
            .lock()
            .expect("data-directory lock poisoned");
        guard
            .as_ref()
            .is_some_and(|guard| owns_directory(guard, &inputs.data_directory).is_ok())
    };
    let installer = create_installer(application, &source, &inputs.data_directory, owned);
    let Some((executable, installer)) = checked_install(source, installer, &inputs.chat_host_slot)
    else {
        start_chat_host_with_launches(application, &inputs);
        return;
    };
    let application = application.clone();
    tauri::async_runtime::spawn(async move {
        let directory = inputs.data_directory.clone();
        let check =
            tauri::async_runtime::spawn_blocking(move || verify_installation_at_launch(&directory))
                .await
                .unwrap_or_else(|_| LaunchCheck::Damaged("the launch check stopped".into()));
        installer.set_launch_check(&check);
        match check {
            LaunchCheck::Installed(_) => {
                if start_chat_host_with_launches(&application, &inputs).is_none() {
                    inputs.chat_host_slot.withdraw_expected_host();
                }
            }
            LaunchCheck::Damaged(why) => {
                eprintln!("[chat-host] installed runtime is damaged: {why}");
                inputs.chat_host_slot.withdraw_expected_host();
                stop_recorded_chat_host(&inputs.data_directory, &executable).await;
            }
        }
    });
}

/// The installed release to check before its host starts, or `None` for a
/// source that starts at once. Startup reconciliation runs while the tree is
/// hashed, so the slot is marked as expecting a host first: an automated
/// chat decision then waits for it instead of being spent (b031e68f).
fn checked_install<I>(
    source: ChatHostExecutable,
    installer: Option<I>,
    slot: &ChatHostSlot,
) -> Option<(PathBuf, I)> {
    match (source, installer) {
        (ChatHostExecutable::Installed { executable, .. }, Some(installer)) => {
            slot.expect_host();
            Some((executable, installer))
        }
        _ => None,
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
        let guard = ownership
            .guard
            .lock()
            .expect("data-directory lock poisoned");
        start_chat_host(application, guard.as_ref()?, &inputs.data_directory)?
    };
    application
        .state::<DesktopStartupTrace>()
        .record("chat-host-started");
    let state = application.state::<DesktopServiceState>();
    let router = state
        .chat_router
        .get_or_init(|| EnvironmentRouter::new(inputs.database.clone()));
    let mut watcher = state
        .chat_watcher
        .lock()
        .expect("chat watcher lock poisoned");
    if watcher.is_none() {
        *watcher = Some(install_chat_launches(
            &supervisor,
            &inputs.chat_host_slot,
            router,
            inputs.database.clone(),
            inputs.ticket_authority.clone(),
        ));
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

    fn after_failed(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.hold.release_after_failure(self.running());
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
struct HeldSupervisor {
    hold: Mutex<Option<SupervisorHold>>,
    /// Whether the latest `take` made the hold, rather than finding one.
    taken_last: AtomicBool,
}

impl HeldSupervisor {
    fn take(&self, running: Option<&ChatHostSupervisor>) {
        let mut hold = self.hold.lock().expect("install hold lock poisoned");
        let fresh = hold.is_none() && running.is_some();
        if hold.is_none() {
            *hold = running.map(ChatHostSupervisor::hold);
        }
        self.taken_last.store(fresh, Ordering::SeqCst);
    }

    #[cfg(test)]
    fn is_held(&self) -> bool {
        self.hold
            .lock()
            .expect("install hold lock poisoned")
            .is_some()
    }

    /// A failed file install: drops the hold only when its own `take` made
    /// it, then restarts `running`. A hold kept from a failed reinstall,
    /// whose tree is already gone, stays until an install succeeds.
    fn release_after_failure(&self, running: Option<Arc<ChatHostSupervisor>>) -> bool {
        if !self.taken_last.swap(false, Ordering::SeqCst) {
            return false;
        }
        drop(self.hold.lock().expect("install hold lock poisoned").take());
        if let Some(supervisor) = running {
            supervisor.restart();
        }
        true
    }

    /// Drops the hold, then restarts `running`, or says none runs.
    fn release_into(&self, running: Option<Arc<ChatHostSupervisor>>) -> AfterInstall {
        self.taken_last.store(false, Ordering::SeqCst);
        drop(self.hold.lock().expect("install hold lock poisoned").take());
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

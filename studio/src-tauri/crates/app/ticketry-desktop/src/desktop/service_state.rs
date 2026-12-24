//! Tauri-managed state for process-local services and desktop events.

use std::collections::HashSet;
use std::sync::{Mutex, atomic::AtomicBool};
use tauri::Emitter;

use crate::desktop::readiness_publication::ReadinessPublication;
use crate::desktop::runtime_configuration::RuntimeStartupConfiguration;
use crate::desktop::service_health::ServiceHealth;
use crate::desktop::user_notices::UserNotice;

pub const HEALTH_EVENT: &str = "desktop-service-health";
pub const USER_NOTICE_EVENT: &str = "desktop-user-notice";

pub struct DesktopServiceState {
    pub planner_runtime: Mutex<Option<ticketry_planner::PlannerService>>,
    /// The phone link, on or off; empty until startup has read its file.
    pub(crate) phone_link: Mutex<Option<std::sync::Arc<ticketry_phone_link::PhoneLinkService>>>,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) board_sync_runtime: Mutex<Option<super::board_sync_runtime::BoardSyncRuntime>>,
    /// The supervised chat host; agent-chat builds only.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub chat_host: Mutex<Option<std::sync::Arc<ticketry_chat_host::ChatHostSupervisor>>>,
    /// Independent runtime owners for each attached environment.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) attached_hosts: Mutex<
        std::collections::BTreeMap<String, crate::desktop::attached_chat_host::AttachedRuntime>,
    >,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) chat_router:
        std::sync::OnceLock<std::sync::Arc<ticketry_chat_host::EnvironmentRouter>>,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) chat_device_edit: tokio::sync::Mutex<()>,
    /// This launch's chat server, fixed at startup (plan S5).
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) chat_launch_mode:
        std::sync::OnceLock<crate::desktop::attached_chat_host::LaunchMode>,
    /// The chat watcher (recovery included); agent-chat builds only.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub chat_watcher: Mutex<Option<ticketry_chat_host::ChatWatcherRuntime>>,
    /// Why there is no supervised chat host, once startup has decided.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) chat_host_absence: Mutex<Option<crate::desktop::chat_host_runtime::ChatHostAbsence>>,
    /// What startup saved to start the host again after an install.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) chat_host_start:
        Mutex<Option<crate::desktop::chat_host_startup::ChatHostStartInputs>>,
    /// The pinned runtime's installer, or why this launch has none; set once
    /// at startup.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    pub(crate) chat_host_installer: std::sync::OnceLock<
        Result<
            std::sync::Arc<ticketry_chat_host::ChatHostInstaller>,
            ticketry_chat_host::InstallRefusal,
        >,
    >,
    pub mcp_runtime: Mutex<Option<ticketry_mcp::McpRuntime>>,
    pub terminal_runtime:
        Mutex<Option<std::sync::Arc<ticketry_terminal::TerminalLifecycleRuntime>>>,
    pub hook_spool_runtime: Mutex<Option<ticketry_runs::HookSpoolRuntime>>,
    pub execution_runtime: Mutex<Option<ticketry_agent_execution::ExecutionReconciliationRuntime>>,
    pub terminal_launch: Mutex<Option<ticketry_terminal::TerminalLaunchService>>,
    pub output_sweep: Mutex<Option<ticketry_terminal::LiveOutputSweepRuntime>>,
    pub configuration: Mutex<Option<RuntimeStartupConfiguration>>,
    pub health: Mutex<ServiceHealth>,
    pub notices: Mutex<Vec<UserNotice>>,
    pub notice_ids: Mutex<HashSet<String>>,
    pub readiness: ReadinessPublication,
    pub stopping: AtomicBool,
}

impl DesktopServiceState {
    pub fn new() -> Self {
        Self {
            planner_runtime: Mutex::new(None),
            phone_link: Mutex::new(None),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            board_sync_runtime: Mutex::new(None),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_host: Mutex::new(None),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            attached_hosts: Mutex::new(std::collections::BTreeMap::new()),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_router: std::sync::OnceLock::new(),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_device_edit: tokio::sync::Mutex::new(()),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_launch_mode: std::sync::OnceLock::new(),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_watcher: Mutex::new(None),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_host_absence: Mutex::new(None),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_host_start: Mutex::new(None),
            #[cfg(all(target_os = "macos", feature = "agent-chat"))]
            chat_host_installer: std::sync::OnceLock::new(),
            mcp_runtime: Mutex::new(None),
            terminal_runtime: Mutex::new(None),
            hook_spool_runtime: Mutex::new(None),
            execution_runtime: Mutex::new(None),
            terminal_launch: Mutex::new(None),
            output_sweep: Mutex::new(None),
            configuration: Mutex::new(None),
            health: Mutex::new(ServiceHealth::starting()),
            notices: Mutex::new(Vec::new()),
            notice_ids: Mutex::new(HashSet::new()),
            readiness: ReadinessPublication::new(),
            stopping: AtomicBool::new(false),
        }
    }

    pub fn record_health(&self, health: ServiceHealth) {
        *self.health.lock().expect("service health lock poisoned") = health;
    }

    pub fn publish(&self, application: &tauri::AppHandle, health: ServiceHealth) {
        self.record_health(health.clone());
        let _ = application.emit(HEALTH_EVENT, health);
    }

    pub fn retain_notice(&self, notice: UserNotice) -> bool {
        let inserted = self
            .notice_ids
            .lock()
            .expect("user notice id lock poisoned")
            .insert(notice.id.clone());
        if inserted {
            self.notices
                .lock()
                .expect("user notice lock poisoned")
                .push(notice);
        }
        inserted
    }

    pub fn configuration(&self) -> Result<RuntimeStartupConfiguration, String> {
        let mut configuration = self
            .configuration
            .lock()
            .expect("runtime configuration lock poisoned")
            .clone()
            .ok_or_else(|| {
                "Ticketry is still starting; wait for its service-health event".to_owned()
            })?;
        configuration.service_health = self
            .health
            .lock()
            .expect("service health lock poisoned")
            .clone();
        configuration.initial_notices = self
            .notices
            .lock()
            .expect("user notice lock poisoned")
            .clone();
        configuration.planner_endpoint = if configuration.service_health.state
            == super::service_health::ServiceHealthState::Ready
        {
            self.planner_runtime
                .lock()
                .expect("planner runtime lock poisoned")
                .as_ref()
                .map(|runtime| runtime.endpoint().clone())
        } else {
            None
        };
        Ok(configuration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::runtime_configuration::rust_runtime_configuration;

    #[test]
    fn runtime_configuration_uses_live_health_after_failed_publication() {
        let state = DesktopServiceState::new();
        let stored_configuration = rust_runtime_configuration();
        *state
            .configuration
            .lock()
            .expect("runtime configuration lock poisoned") = Some(stored_configuration);
        let failed = ServiceHealth::failed_runtime(
            "runtime stopped".to_owned(),
            std::path::Path::new("/tmp/ticketry.log"),
        );
        state.record_health(failed.clone());

        let configuration = state.configuration().expect("runtime configuration");

        assert_eq!(configuration.service_health, failed);
    }
}

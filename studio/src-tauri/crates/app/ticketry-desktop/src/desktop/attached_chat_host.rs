//! Independent observers and launch/watch owners for saved local T3 environments.

use std::sync::Arc;

use tauri::{AppHandle, Manager, Runtime};
use ticketry_chat_host::{
    AttachedHost, AttachedHostConfig, ChatEndpoint, ChatHostConfig, ChatHostExecutable,
    ChatHostStatus, ChatRunHost, ChatWatcherRuntime, DEV_ENDPOINT_VARIABLE, EnvironmentRouter,
    ServerMode, read_chat_device_default, saved_connections,
};

use super::chat_host_runtime::{publish_attached, relay};
use super::chat_host_startup::ChatHostStartInputs;
use super::service_state::DesktopServiceState;
use super::t3_code_search_ports::T3_CODE_SEARCH_PORTS;
use crate::agent_chat::AgentChatState;

/// The device kind used by the legacy default status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LaunchMode {
    #[default]
    BuiltIn,
    Attached,
}

/// The launch mode, and the environment setting that overrode the saved
/// mode, if one did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LaunchChoice {
    pub(crate) mode: LaunchMode,
    pub(crate) overridden_by: Option<&'static str>,
}

const EXECUTABLE_OVERRIDE: &str = "TICKETRY_T3_EXECUTABLE";

impl LaunchChoice {
    /// Reads the saved mode for `data_directory`; called once per launch.
    pub(crate) fn read(data_directory: &std::path::Path) -> Self {
        Self::choose(
            read_chat_device_default(data_directory)
                .map(|default| default.mode)
                .unwrap_or_default(),
            &ChatHostExecutable::resolve(data_directory),
            std::env::var_os(DEV_ENDPOINT_VARIABLE).is_some(),
        )
    }

    /// The pure choice: an executable override or the development endpoint
    /// file makes the launch built-in, whatever was saved.
    fn choose(saved: ServerMode, executable: &ChatHostExecutable, dev_file_set: bool) -> Self {
        let overridden_by = match executable {
            ChatHostExecutable::Override(_) => Some(EXECUTABLE_OVERRIDE),
            ChatHostExecutable::DevelopmentFile(_) => Some(DEV_ENDPOINT_VARIABLE),
            _ if dev_file_set => Some(DEV_ENDPOINT_VARIABLE),
            _ => None,
        };
        let mode = match (saved, overridden_by) {
            (ServerMode::Attached, None) => LaunchMode::Attached,
            _ => LaunchMode::BuiltIn,
        };
        Self {
            mode,
            overridden_by,
        }
    }
}

/// Phone management uses the built-in supervisor whenever it exists.
pub(crate) fn is_attached_launch(state: &DesktopServiceState) -> bool {
    state
        .chat_host
        .lock()
        .expect("chat host lock poisoned")
        .is_none()
        && (!state
            .attached_hosts
            .lock()
            .expect("attached host lock poisoned")
            .is_empty()
            || state.chat_launch_mode.get() == Some(&LaunchMode::Attached))
}

pub(crate) struct AttachedRuntime {
    pub(crate) host: Arc<AttachedHost>,
    pub(super) run_host: Arc<ChatRunHost>,
    watcher: ChatWatcherRuntime,
    status_task: tokio::task::JoinHandle<()>,
}

impl AttachedRuntime {
    async fn shutdown(self) {
        self.status_task.abort();
        self.watcher.shutdown().await;
        self.host.shutdown().await;
    }
}

pub(crate) fn start_attached_chat_hosts<R: Runtime>(
    application: &AppHandle<R>,
    inputs: &ChatHostStartInputs,
) {
    for connection in saved_connections(&inputs.data_directory) {
        start_attached_environment(
            application,
            inputs,
            &connection.environment_id,
            connection.connected_at,
        );
    }
}

/// Registers one server. A relink of the same environment is observed by its
/// existing poller, and never starts a second watcher.
pub(crate) fn start_attached_environment<R: Runtime>(
    application: &AppHandle<R>,
    inputs: &ChatHostStartInputs,
    environment: &str,
    connected_at: chrono::DateTime<chrono::Utc>,
) {
    if ChatHostConfig::existing_home_environment_id(&inputs.data_directory).as_deref()
        == Some(environment)
    {
        return;
    }
    let state = application.state::<DesktopServiceState>();
    let chat = application.state::<AgentChatState>();
    if !chat.supports_chat_views() || state.stopping.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let mut attached = state
        .attached_hosts
        .lock()
        .expect("attached host lock poisoned");
    if let Some(runtime) = attached.get(environment) {
        if let Some(router) = state.chat_router.get() {
            router.note_attached_sign_in(environment, connected_at);
        }
        runtime.host.check_now();
        return;
    }
    let config = AttachedHostConfig::new(
        inputs.data_directory.clone(),
        Some(inputs.database.clone()),
        T3_CODE_SEARCH_PORTS,
    );
    let runtime = tauri::async_runtime::handle();
    let _context = runtime.inner().enter();
    let host = AttachedHost::start_for(config, environment.to_owned());
    let run_host = ChatRunHost::attached(
        host.clone(),
        inputs.database.clone(),
        inputs.ticket_authority.clone(),
    );
    let router = state
        .chat_router
        .get_or_init(|| EnvironmentRouter::new(inputs.database.clone()));
    if !router.install_attached(environment.to_owned(), connected_at, run_host.clone()) {
        tauri::async_runtime::spawn(async move { host.shutdown().await });
        return;
    }
    chat.attach_router(router.clone());
    if inputs.chat_host_slot.host().is_none() {
        inputs.chat_host_slot.install(router.clone());
    }
    let watcher = ChatWatcherRuntime::start(run_host.clone(), host.subscribe_status());
    let handle = application.clone();
    let mut views = ViewOrigin::default();
    let watched = host.clone();
    let environment_id = environment.to_owned();
    let status_task = runtime
        .inner()
        .spawn(relay(host.subscribe_status(), move |status| {
            let origin = watched
                .endpoint()
                .map(|endpoint| endpoint.origin().to_owned());
            if views.moved(status, origin)
                || matches!(
                    status,
                    ChatHostStatus::Unreachable | ChatHostStatus::Off | ChatHostStatus::Failed(_)
                )
            {
                crate::agent_chat::close_environment_views(&handle, &environment_id);
            }
            publish_attached(&handle, status);
        }));
    attached.insert(
        environment.to_owned(),
        AttachedRuntime {
            host,
            run_host,
            watcher,
            status_task,
        },
    );
}

/// Stops polling only this connection. T3 Code keeps running.
pub(crate) async fn stop_attached_environment(state: &DesktopServiceState, environment: &str) {
    let runtime = state
        .attached_hosts
        .lock()
        .expect("attached host lock poisoned")
        .remove(environment);
    if let Some(router) = state.chat_router.get() {
        router.remove_attached(environment);
    }
    if let Some(runtime) = runtime {
        runtime.shutdown().await;
    }
}

pub(crate) fn stop_attached_chat_hosts(state: &DesktopServiceState) {
    let attached = std::mem::take(
        &mut *state
            .attached_hosts
            .lock()
            .expect("attached host lock poisoned"),
    );
    tauri::async_runtime::block_on(async {
        for (environment, runtime) in attached {
            if let Some(router) = state.chat_router.get() {
                router.remove_attached(&environment);
            }
            runtime.shutdown().await;
        }
    });
}

pub(crate) fn check_attached_hosts(state: &DesktopServiceState) -> bool {
    let attached = state
        .attached_hosts
        .lock()
        .expect("attached host lock poisoned");
    for runtime in attached.values() {
        runtime.host.check_now();
    }
    !attached.is_empty()
}

/// The origin the chat views were built on. A Ready host on another origin
/// means every view is closed, so selection rebuilds it there: an old view's
/// navigation lock is fixed to its own origin (plan S5, D-91).
#[derive(Default)]
struct ViewOrigin {
    last: Option<String>,
}

impl ViewOrigin {
    fn moved(&mut self, status: &ChatHostStatus, origin: Option<String>) -> bool {
        if *status != ChatHostStatus::Ready {
            return false;
        }
        let Some(origin) = origin else {
            return false;
        };
        let moved = self.last.as_ref().is_some_and(|last| *last != origin);
        self.last = Some(origin);
        moved
    }
}

#[cfg(test)]
#[path = "attached_chat_host_tests.rs"]
mod tests;

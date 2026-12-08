//! The user's own T3 Code server as this launch's chat host (plan S5).
//!
//! The launch mode is read from `server-mode.json` once per launch, when the
//! chat views' state is built, and kept for the whole launch: switching the
//! radio changes the file, never the running host. `TICKETRY_T3_EXECUTABLE`
//! and the development endpoint file win over the saved mode.
//!
//! An attached launch never starts the built-in supervisor, never installs,
//! and never starts, stops or signals the user's server (plan D11). The only
//! process it may stop is a built-in sidecar left from an earlier launch,
//! through the identity-checked `stop_recorded_chat_host`.

use tauri::{AppHandle, Manager};
use ticketry_chat_host::{
    read_server_mode, stop_recorded_chat_host, AttachedHost, AttachedHostConfig,
    ChatHostExecutable, ChatHostStatus, ChatRunHost, ChatWatcherRuntime, InstallRefusal,
    ServerMode, DEV_ENDPOINT_VARIABLE,
};

use super::chat_host_runtime::{publish_attached, relay};
use super::chat_host_startup::ChatHostStartInputs;
use super::service_state::DesktopServiceState;
use crate::agent_chat::AgentChatState;

/// Which chat server this launch uses, fixed for the launch.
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

/// Ports the search for a moved server may look on: none until S9 adds
/// T3 Code's range here (plan D19).
const NO_SEARCH: std::ops::RangeInclusive<u16> = 1..=0;

impl LaunchChoice {
    /// Reads the saved mode for `data_directory`; called once per launch.
    pub(crate) fn read(data_directory: &std::path::Path) -> Self {
        Self::choose(
            read_server_mode(data_directory),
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

/// True when this launch uses the user's own server.
pub(crate) fn is_attached_launch(state: &DesktopServiceState) -> bool {
    state.chat_launch_mode.get() == Some(&LaunchMode::Attached)
}

/// Starts the attached host: no installer, no supervisor. Installs the chat
/// run host and its watcher, hands the host to the chat views, and relays
/// its status, rebuilding chat views when its origin changes.
pub(crate) fn start_attached_chat_host(application: &AppHandle, inputs: &ChatHostStartInputs) {
    let state = application.state::<DesktopServiceState>();
    let _ = state
        .chat_host_installer
        .set(Err(InstallRefusal::AttachedServer));
    stop_left_built_in_sidecar(inputs);
    let chat = application.state::<AgentChatState>();
    if !chat.uses_attached_host() || state.stopping.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let config = AttachedHostConfig::new(
        inputs.data_directory.clone(),
        super::chat_launch_runtime::run_store(application),
        NO_SEARCH,
    );
    let runtime = tauri::async_runtime::handle();
    let _context = runtime.inner().enter();
    let host = AttachedHost::start(config);
    *state
        .attached_host
        .lock()
        .expect("attached host lock poisoned") = Some(host.clone());
    chat.attach_attached_host(host.clone());
    if inputs.chat_host_slot.host().is_none() {
        let run_host = ChatRunHost::attached(
            host.clone(),
            inputs.database.clone(),
            inputs.ticket_authority.clone(),
        );
        run_host.follow_switch(state.chat_switch_pending.clone());
        inputs.chat_host_slot.install(run_host.clone());
        *state
            .chat_watcher
            .lock()
            .expect("chat watcher lock poisoned") =
            Some(ChatWatcherRuntime::start(run_host, host.subscribe_status()));
    }
    let handle = application.clone();
    let mut views = ViewOrigin::default();
    let watched = host.clone();
    tauri::async_runtime::spawn(relay(host.subscribe_status(), move |status| {
        let origin = watched.endpoint().map(|endpoint| {
            use ticketry_chat_host::ChatEndpoint;
            endpoint.origin().to_owned()
        });
        if views.moved(status, origin) {
            crate::agent_chat::reset_agent_chat_for_page_load(&handle);
        }
        publish_attached(&handle, status);
    }));
    eprintln!("[chat-host] attached host started");
}

/// A built-in sidecar from an earlier launch is stopped only through the
/// identity check, and only for an installed release.
fn stop_left_built_in_sidecar(inputs: &ChatHostStartInputs) {
    if let ChatHostExecutable::Installed { executable, .. } =
        ChatHostExecutable::resolve(&inputs.data_directory)
    {
        let directory = inputs.data_directory.clone();
        tauri::async_runtime::spawn(async move {
            stop_recorded_chat_host(&directory, &executable).await;
        });
    }
}

/// Stops polling the user's server; nothing on it is touched.
pub(crate) fn stop_attached_chat_host(state: &DesktopServiceState) {
    let host = state
        .attached_host
        .lock()
        .expect("attached host lock poisoned")
        .take();
    if let Some(host) = host {
        tauri::async_runtime::block_on(host.shutdown());
    }
}

/// Check again: one poll now, with the authenticated read.
pub(crate) fn check_attached_host(state: &DesktopServiceState) -> bool {
    let host = state
        .attached_host
        .lock()
        .expect("attached host lock poisoned")
        .clone();
    host.map(|host| host.check_now()).is_some()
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

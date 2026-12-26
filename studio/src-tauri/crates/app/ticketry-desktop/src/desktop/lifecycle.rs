//! Application lifecycle: what each Tauri run event means for the process,
//! and the teardown every exit path must perform.

use std::sync::atomic::Ordering;
use tauri::Manager;

use crate::desktop::data_directory::{
    DesktopDataDirectoryOwnership, release_data_directory_ownership,
};
use crate::desktop::service_state::DesktopServiceState;
use crate::native_terminal;
use ticketry_terminal::ViewerCommandState;

pub const MAIN_WINDOW_LABEL: &str = "main";
/// The label of Ticketry's own page. Host commands gate on the calling web view,
/// not its window: chat views are children of the main window with other labels.
pub const MAIN_WEBVIEW_LABEL: &str = "main";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopLifecycleEvent {
    StartupReady,
    FatalInitialization,
    MainWindowCloseRequested { keep_running: bool },
    ApplicationShutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopLifecycleAction {
    Continue,
    Exit(i32),
    HideMainWindow,
    Finished,
}

pub fn lifecycle_action(event: DesktopLifecycleEvent) -> DesktopLifecycleAction {
    match event {
        DesktopLifecycleEvent::StartupReady => DesktopLifecycleAction::Continue,
        DesktopLifecycleEvent::FatalInitialization => DesktopLifecycleAction::Exit(1),
        DesktopLifecycleEvent::MainWindowCloseRequested { keep_running: true } => {
            DesktopLifecycleAction::HideMainWindow
        }
        DesktopLifecycleEvent::MainWindowCloseRequested {
            keep_running: false,
        } => DesktopLifecycleAction::Exit(0),
        DesktopLifecycleEvent::ApplicationShutdown => DesktopLifecycleAction::Finished,
    }
}

pub fn detach_transient_viewers(application: &tauri::AppHandle) {
    // These views live outside the WebView. Detaching them on both page reload
    // and application exit prevents a stale native surface from covering the
    // freshly loaded Studio layout without signalling or killing durable tmux
    // sessions.
    application.state::<ViewerCommandState>().detach_all();
    application
        .state::<native_terminal::NativeTerminalState>()
        .detach_all();
}

/// The teardown every exit path performs, whether the user closed the window
/// or an installed update is about to relaunch the process.
///
/// Restarting into an update runs this first so the new process finds a
/// released data-directory lock, a clean Session Marker, and no stranded
/// sidecar or terminal processes from the version it replaced.
pub fn tear_down_before_exit(application: &tauri::AppHandle) {
    super::background::reconcile_before_exit(application);
    shutdown_rust_runtime(application);
    detach_transient_viewers(application);
    let ownership = application.state::<DesktopDataDirectoryOwnership>();
    if let Err(error) = ticketry_diagnostics::clean_session_marker(&ownership.data_directory) {
        eprintln!("Ticketry could not remove its Session Marker: {error}");
    }
    release_data_directory_ownership(application);
}

pub fn shutdown_rust_runtime(application: &tauri::AppHandle) {
    crate::desktop::edition_peripherals::release_launchkey(application);
    let state = application.state::<DesktopServiceState>();
    state.stopping.store(true, Ordering::Release);
    shutdown_running_services(application, &state);
}

/// Page reload teardown. These views live outside the WebView, so a reload
/// that leaves them attached lets a stale native surface cover the freshly
/// loaded Studio layout. Neither path signals or kills a durable tmux session.
///
/// This runs inside WebKit's navigation-commit callback, so the native frees
/// are handed to a later main-thread turn rather than performed underneath
/// WebKit.
pub(crate) fn detach_transient_viewers_for_page_load(application: &tauri::AppHandle) {
    application.state::<ViewerCommandState>().detach_all();
    application
        .state::<native_terminal::NativeTerminalState>()
        .detach_all_for_page_load(application);
}

fn shutdown_running_services(application: &tauri::AppHandle, state: &DesktopServiceState) {
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    super::board_sync_runtime::stop(state);
    crate::desktop::phone_link_runtime::stop_phone_link(state);
    crate::desktop::planner_runtime::stop_planner_service(state);
    // Stops supervision only: the sidecar outlives Ticketry and is adopted next launch.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    crate::desktop::chat_host_runtime::stop_chat_host(state);
    // Live document discovery is the first thing to stop: a watcher settling
    // into a store that is about to close would write for a workspace nobody
    // is looking at any more.
    if let Some(launch) =
        application.try_state::<crate::desktop::launch_runtime::DesktopLaunchRuntime>()
    {
        launch.stop_document_watchers();
    }
    let ownership = application.state::<DesktopDataDirectoryOwnership>();
    let unavailable = ticketry_settings::Slice2Readiness::unavailable();
    if ticketry_settings::publish_readiness(&ownership.data_directory, &unavailable).is_ok() {
        state.readiness.record(&unavailable);
    }
    // Runs status must be closed before the pair goes down, so a relaunch
    // never inherits a `ready: true` record from a process that is gone.
    let _ = crate::desktop::runs_handoff::close_gate(&ownership.data_directory);
    let _ = crate::desktop::workspace_handoff::close_gate(&ownership.data_directory);
    let output_sweep = state
        .output_sweep
        .lock()
        .expect("output sweep lock poisoned")
        .take();
    if let Some(runtime) = output_sweep {
        tauri::async_runtime::block_on(runtime.shutdown());
    }
    let execution_runtime = state
        .execution_runtime
        .lock()
        .expect("execution runtime lock poisoned")
        .take();
    if let Some(runtime) = execution_runtime {
        tauri::async_runtime::block_on(runtime.shutdown());
    }
    let hook_spool_runtime = state
        .hook_spool_runtime
        .lock()
        .expect("hook spool runtime lock poisoned")
        .take();
    if let Some(runtime) = hook_spool_runtime {
        let _ = tauri::async_runtime::block_on(runtime.shutdown());
    }
    let terminal_runtime = state
        .terminal_runtime
        .lock()
        .expect("terminal runtime lock poisoned")
        .take();
    if let Some(runtime) = terminal_runtime {
        if let Err(error) = tauri::async_runtime::block_on(runtime.shutdown()) {
            eprintln!("Ticketry could not finish terminal shutdown: {error}");
        }
    }
    let mcp_runtime = state
        .mcp_runtime
        .lock()
        .expect("MCP runtime lock poisoned")
        .take();
    if let Some(runtime) = mcp_runtime {
        tauri::async_runtime::block_on(runtime.shutdown());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_lifecycle_outcomes_cover_startup_failure_close_and_shutdown() {
        assert_eq!(
            lifecycle_action(DesktopLifecycleEvent::StartupReady),
            DesktopLifecycleAction::Continue
        );
        assert_eq!(
            lifecycle_action(DesktopLifecycleEvent::FatalInitialization),
            DesktopLifecycleAction::Exit(1)
        );
        assert_eq!(
            lifecycle_action(DesktopLifecycleEvent::MainWindowCloseRequested {
                keep_running: false
            }),
            DesktopLifecycleAction::Exit(0)
        );
        assert_eq!(
            lifecycle_action(DesktopLifecycleEvent::MainWindowCloseRequested {
                keep_running: true
            }),
            DesktopLifecycleAction::HideMainWindow
        );
        assert_eq!(
            lifecycle_action(DesktopLifecycleEvent::ApplicationShutdown),
            DesktopLifecycleAction::Finished
        );
    }
}

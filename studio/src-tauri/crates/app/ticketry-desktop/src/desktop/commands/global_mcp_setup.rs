//! Apply an accepted global MCP setup without waiting for the next start.

use crate::desktop::global_mcp_registration::{
    check_global_mcp_connections, install_desktop_global_mcp, persisted_setup_decision,
    GlobalMcpSetupResult, GlobalMcpStartupContext,
};
use crate::desktop::launch_runtime::DesktopLaunchRuntime;
use crate::desktop::lifecycle::MAIN_WINDOW_LABEL;
use ticketry_data_directory::established_data_directory;

/// Takes no decision argument: registration follows only the persisted
/// setting, so the webview cannot register without a recorded acceptance.
#[tauri::command]
pub(crate) async fn desktop_apply_global_mcp_setup(
    window: tauri::WebviewWindow,
    application: tauri::AppHandle,
    launch: tauri::State<'_, DesktopLaunchRuntime>,
) -> Result<GlobalMcpSetupResult, String> {
    if window.label() != MAIN_WINDOW_LABEL {
        return Err("Global MCP setup is restricted to the local main window.".to_owned());
    }
    let database = launch.commands()?.clone();
    let data_directory = established_data_directory().map_err(|error| error.to_string())?;
    let decision = persisted_setup_decision(&database).await;
    install_desktop_global_mcp(application, data_directory, decision).await
}

/// Re-read and probe the provider configuration without repairing or accepting it.
/// The caller cannot supply an executable, arguments, environment or paths.
#[tauri::command]
pub(crate) async fn desktop_check_global_mcp_connections(
    window: tauri::WebviewWindow,
    launch: tauri::State<'_, DesktopLaunchRuntime>,
) -> Result<GlobalMcpSetupResult, String> {
    if window.label() != MAIN_WINDOW_LABEL {
        return Err("Global MCP checks are restricted to the local main window.".to_owned());
    }
    let database = launch.commands()?.clone();
    let data_directory = established_data_directory()
        .map_err(|_| "Ticketry data directory is unavailable.".to_owned())?;
    let decision = persisted_setup_decision(&database).await;
    let context =
        GlobalMcpStartupContext::for_desktop(std::path::PathBuf::new(), data_directory, decision);
    Ok(check_global_mcp_connections(context).await)
}

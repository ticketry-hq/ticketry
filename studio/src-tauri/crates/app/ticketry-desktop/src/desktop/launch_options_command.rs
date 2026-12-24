//! What the start box reads before a person starts an agent.

use serde::Serialize;
use tauri::{Runtime, State, Webview};

use super::{launch_runtime::DesktopLaunchRuntime, main_webview::require_main_webview};

const RESTRICTED: &str = "Agent options are restricted to Ticketry’s main web view";

/// The accounts and models each Board Mac can run now.
#[tauri::command]
pub(crate) async fn desktop_launch_options<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
) -> Result<serde_json::Value, String> {
    require_main_webview(&webview, RESTRICTED)?;
    let database = launch.commands()?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    {
        use tauri::Manager;

        let data_directory = ticketry_data_directory::established_data_directory()
            .map_err(|error| error.to_string())?;
        let selected = super::board_readiness::selected_local_host(webview.app_handle()).ok();
        let options = super::launch_options::read(database, &data_directory, selected).await?;
        serde_json::to_value(options).map_err(|error| error.to_string())
    }
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = database;
        Ok(serde_json::json!({ "macs": [], "favorites": [] }))
    }
}

/// Why a ticket's automatic start is waiting.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WaitingLaunch {
    /// The stage it is for; a ticket that moved on is not waiting any more.
    state_id: String,
    code: String,
    message: String,
}

/// The newest automatic start of the ticket that has not run, if any.
#[tauri::command]
pub(crate) async fn desktop_waiting_launch<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    issue_id: String,
) -> Result<Option<WaitingLaunch>, String> {
    require_main_webview(&webview, RESTRICTED)?;
    let rejections =
        ticketry_work_management::rejections_for_work_item(launch.commands()?, &issue_id)
            .await
            .map_err(|error| error.to_string())?;
    Ok(rejections
        .into_iter()
        .find(|rejection| rejection.recoverable)
        .map(|rejection| WaitingLaunch {
            state_id: rejection.destination_state_id,
            code: rejection.code,
            message: rejection.message,
        }))
}

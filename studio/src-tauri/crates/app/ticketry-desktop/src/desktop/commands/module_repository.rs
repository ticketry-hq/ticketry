use std::path::Path;

use crate::desktop::{launch_runtime::DesktopLaunchRuntime, lifecycle::MAIN_WEBVIEW_LABEL};

#[tauri::command]
pub(crate) async fn desktop_prepare_board_module_folder(
    webview: tauri::Webview,
    launch: tauri::State<'_, DesktopLaunchRuntime>,
    module_id: String,
    source_mac_id: String,
    repository_address: String,
    path: String,
    mode: String,
) -> Result<(), String> {
    if webview.label() != MAIN_WEBVIEW_LABEL {
        return Err("Module folder setup is restricted to the local main window.".into());
    }
    let clone_repository = match mode.as_str() {
        "clone" => true,
        "existing" => false,
        _ => return Err("Choose whether to clone or use an existing repository.".into()),
    };
    ticketry_workspace_runtime::prepare_board_module_folder(
        launch.commands()?,
        &module_id,
        &source_mac_id,
        &repository_address,
        Path::new(&path),
        clone_repository,
    )
    .await
}

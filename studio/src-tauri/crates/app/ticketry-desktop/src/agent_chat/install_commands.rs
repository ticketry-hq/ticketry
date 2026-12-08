//! The page's chat host install commands (D-43): read the status, install,
//! cancel, install from a chosen file and reinstall.
//!
//! Each refuses any caller but Ticketry's main page. A command that cannot
//! act answers a refusal value, `{"refused": "unsupported" | "external" |
//! "notOwned" | "busy"}`; otherwise it answers the install status. The page
//! never sends a path: the file comes from the native chooser.

use std::sync::Arc;

use serde::Serialize;
use tauri::{Manager, Runtime, Webview};
use tauri_plugin_dialog::{DialogExt, FilePath};
use ticketry_chat_host::{ChatHostInstallStatus, ChatHostInstaller, InstallRefusal};

use crate::desktop::archive_file_selection::absolute_archive_path;
use crate::desktop::chat_host_install_runtime::{install_status, installer};
use crate::desktop::main_webview::require_main_webview;
use crate::desktop::service_state::DesktopServiceState;

const INSTALL_REFUSAL: &str = "chat host install commands are restricted to Ticketry's main web view";

/// What an install command answers: the status after acting, or why not.
#[derive(Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum InstallAnswer {
    Status(ChatHostInstallStatus),
    Refused { refused: InstallRefusal },
}

fn installer_for<R: Runtime>(webview: &Webview<R>) -> Result<Arc<ChatHostInstaller>, InstallRefusal> {
    match webview.app_handle().try_state::<DesktopServiceState>() {
        Some(state) => installer(&state),
        None => Err(InstallRefusal::Busy),
    }
}

/// Acts through the installer and answers its status, or the refusal.
fn act<R: Runtime>(
    webview: &Webview<R>,
    action: impl FnOnce(&Arc<ChatHostInstaller>) -> Result<(), InstallRefusal>,
) -> InstallAnswer {
    match installer_for(webview).and_then(|installer| action(&installer).map(|()| installer)) {
        Ok(installer) => InstallAnswer::Status(installer.status()),
        Err(refused) => InstallAnswer::Refused { refused },
    }
}

/// True while an install runs; a file install or reinstall then refuses busy.
fn running(status: &ChatHostInstallStatus) -> bool {
    matches!(
        status,
        ChatHostInstallStatus::Downloading { .. }
            | ChatHostInstallStatus::Retrying { .. }
            | ChatHostInstallStatus::Verifying
            | ChatHostInstallStatus::Unpacking { .. }
    )
}

/// The chooser's answer: cancelled leaves the status as it was.
fn install_chosen(
    installer: &Arc<ChatHostInstaller>,
    selection: Option<FilePath>,
) -> Result<InstallAnswer, String> {
    let Some(path) = absolute_archive_path(selection)? else {
        return Ok(InstallAnswer::Status(installer.status()));
    };
    Ok(match installer.install_from_file(path) {
        Ok(()) => InstallAnswer::Status(installer.status()),
        Err(refused) => InstallAnswer::Refused { refused },
    })
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install_status<R: Runtime>(
    webview: Webview<R>,
) -> Result<ChatHostInstallStatus, String> {
    require_main_webview(&webview, INSTALL_REFUSAL)?;
    Ok(webview
        .app_handle()
        .try_state::<DesktopServiceState>()
        .map_or(ChatHostInstallStatus::Checking, |state| install_status(&state)))
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install<R: Runtime>(
    webview: Webview<R>,
) -> Result<InstallAnswer, String> {
    require_main_webview(&webview, INSTALL_REFUSAL)?;
    Ok(act(&webview, ChatHostInstaller::install))
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install_cancel<R: Runtime>(
    webview: Webview<R>,
) -> Result<InstallAnswer, String> {
    require_main_webview(&webview, INSTALL_REFUSAL)?;
    Ok(match installer_for(&webview) {
        Ok(installer) => {
            installer.cancel().await;
            InstallAnswer::Status(installer.status())
        }
        Err(refused) => InstallAnswer::Refused { refused },
    })
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install_from_file<R: Runtime>(
    webview: Webview<R>,
) -> Result<InstallAnswer, String> {
    require_main_webview(&webview, INSTALL_REFUSAL)?;
    let installer = match installer_for(&webview) {
        Ok(installer) if running(&installer.status()) => Err(InstallRefusal::Busy),
        found => found,
    };
    let installer = match installer {
        Ok(installer) => installer,
        Err(refused) => return Ok(InstallAnswer::Refused { refused }),
    };
    let window = webview.window();
    let selection = webview
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("T3 Code release (.tar.gz)", &["gz"])
        .blocking_pick_file();
    install_chosen(&installer, selection)
}

#[tauri::command]
pub(crate) async fn agent_chat_host_reinstall<R: Runtime>(
    webview: Webview<R>,
) -> Result<InstallAnswer, String> {
    require_main_webview(&webview, INSTALL_REFUSAL)?;
    Ok(act(&webview, ChatHostInstaller::reinstall))
}

#[cfg(test)]
#[path = "install_commands_tests.rs"]
mod tests;

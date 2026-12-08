//! Every desktop capability the webview may invoke. Each command names its
//! own authority: the main window only, no caller-supplied program, path,
//! port, or environment value.

pub(crate) mod directory_trust;
pub(crate) mod global_mcp_setup;
pub(crate) mod terminal_viewer;

use std::path::PathBuf;
use tauri_plugin_dialog::DialogExt;

use crate::desktop::folder_selection::absolute_folder_path;
use crate::desktop::frontend_log::{append_frontend_log, frontend_log_line};
use crate::desktop::launch_runtime::DesktopLaunchRuntime;
use crate::desktop::lifecycle::MAIN_WEBVIEW_LABEL;
use crate::desktop::runtime_configuration::RuntimeStartupConfiguration;
use crate::desktop::service_state::DesktopServiceState;
use ticketry_tool_discovery as discovery;

use serde::Serialize;

#[tauri::command]
pub fn desktop_runtime_configuration(
    state: tauri::State<'_, DesktopServiceState>,
) -> Result<RuntimeStartupConfiguration, String> {
    state.configuration()
}

#[tauri::command]
pub async fn desktop_launch_default_coding_agent(
    webview: tauri::Webview,
    issue_id: String,
    host: Option<String>,
    services: tauri::State<'_, DesktopServiceState>,
    launch: tauri::State<'_, DesktopLaunchRuntime>,
) -> Result<serde_json::Value, String> {
    if webview.label() != MAIN_WEBVIEW_LABEL {
        return Err("agent launch is restricted to the local main window".to_owned());
    }
    // A person's choice of host ("Run in terminal"); absent, Rust resolves
    // the stored default (D-9). A Chat host that cannot take the run is
    // refused in delivery before any incumbent is touched.
    let host = chosen_host(host.as_deref())?;
    // Reuse the pool composition already opened. A pool per click would
    // re-run the launch-policy DDL and take an exclusive write lock on a
    // `state.db` several writers are already sharing.
    let database = launch.commands()?;
    let resolver = ticketry_work_management::LaunchPolicyResolver::new(database.clone());
    let decision = resolver
        .resolve(ticketry_work_management::LaunchPolicyRequest {
            task_id: issue_id,
            destination_state_id: None,
            provider_override: None,
            caller_scope: ticketry_work_management::CallerScope::Interactive,
            idempotency_key: uuid::Uuid::new_v4().simple().to_string(),
            handoff: false,
            host,
        })
        .await
        .map_err(|error| error.code().to_owned())?;
    let decision = ticketry_work_management::record(database, &decision)
        .await
        .map_err(|error| error.code().to_owned())?;
    let terminal_launch = services
        .terminal_launch
        .lock()
        .expect("terminal launch lock poisoned")
        .clone()
        .ok_or_else(|| "terminal launch is unavailable".to_owned())?;
    let cleanup = ticketry_terminal::TerminalCleanupService::with_tmux(database.clone());
    let session = ticketry_agent_execution::execute_launch_delivery(
        database,
        &terminal_launch,
        &cleanup,
        &decision,
    )
    .await?;
    Ok(serde_json::json!({ "agent_run_id": session.agent_run_id }))
}

/// The host a person chose, allowlisted; an unknown value is refused.
fn chosen_host(host: Option<&str>) -> Result<Option<String>, String> {
    match host {
        None => Ok(None),
        Some(value) => ticketry_runs::RunHostKind::parse(value)
            .map(|kind| Some(kind.as_str().to_owned()))
            .ok_or_else(|| "launch_host_invalid".to_owned()),
    }
}

/// Bridge from the local main webview to the optional process log.
#[tauri::command]
pub fn desktop_append_frontend_log(
    webview: tauri::Webview,
    _state: tauri::State<'_, DesktopServiceState>,
    log: tauri::State<'_, ticketry_diagnostics::FileLog>,
    level: String,
    message: String,
) -> Result<(), String> {
    if webview.label() != MAIN_WEBVIEW_LABEL {
        return Err("frontend logs are restricted to the local main window".to_owned());
    }
    let line = frontend_log_line(&level, &message)?;
    append_frontend_log(&log, &line)
}

#[tauri::command]
pub fn desktop_file_logging_enabled(
    webview: tauri::Webview,
    log: tauri::State<'_, ticketry_diagnostics::FileLog>,
) -> Result<bool, String> {
    if webview.label() != MAIN_WEBVIEW_LABEL {
        return Err("file logging status is restricted to the local main window".to_owned());
    }
    Ok(log.is_enabled())
}

/// A startup failure is retried by restarting the one in-process runtime.
#[tauri::command]
pub fn desktop_retry_services(
    _application: tauri::AppHandle,
    _state: tauri::State<'_, DesktopServiceState>,
) -> Result<(), String> {
    Err(
        "Ticketry's in-process runtime could not recover; restart the application to retry startup"
            .to_owned(),
    )
}

/// Open one directory-only native chooser parented to the local main window.
/// The webview receives only the selected absolute path or cancellation.
#[tauri::command]
pub async fn desktop_pick_folder(webview: tauri::Webview) -> Result<Option<String>, String> {
    if webview.label() != MAIN_WEBVIEW_LABEL {
        return Err("native folder picker is restricted to the main window".to_owned());
    }
    absolute_folder_path(
        webview
            .dialog()
            .file()
            .set_parent(&webview.window())
            .blocking_pick_folder(),
    )
}

#[derive(Serialize)]
pub struct ModuleFolderValidation {
    valid: bool,
    reason: Option<&'static str>,
}

/// Validate a user-selected local folder without exposing a general filesystem
/// command to the webview.
#[tauri::command]
pub fn desktop_validate_module_folder(path: String) -> ModuleFolderValidation {
    match ticketry_work_management::validate_configured_module_folder(Some(&path)) {
        Ok(_) => ModuleFolderValidation {
            valid: true,
            reason: None,
        },
        Err(error) => {
            let reason = match error {
                ticketry_work_management::ModuleFolderFailure::Relative
                | ticketry_work_management::ModuleFolderFailure::Unset => {
                    "module_folder_not_absolute"
                }
                ticketry_work_management::ModuleFolderFailure::Missing
                | ticketry_work_management::ModuleFolderFailure::Inaccessible => {
                    "module_folder_missing"
                }
                ticketry_work_management::ModuleFolderFailure::NotDirectory => {
                    "module_folder_not_a_directory"
                }
            };
            ModuleFolderValidation {
                valid: false,
                reason: Some(reason),
            }
        }
    }
}

/// Read-only, zero-argument preflight.  The webview can request the fixed
/// report but cannot name a program, path, argument, or environment value.
#[tauri::command]
pub fn desktop_preflight_report() -> discovery::PreflightReport {
    discovery::preflight_report()
}

/// Approve one explicit path only for a named supported tool. Rust validates
/// it before writing, and the command deliberately accepts no argv or shell.
#[tauri::command]
pub fn desktop_approve_executable_path(
    tool: discovery::SupportedTool,
    path: String,
) -> Result<discovery::ToolDiagnostic, String> {
    discovery::approve_executable_path(tool, PathBuf::from(path))
}

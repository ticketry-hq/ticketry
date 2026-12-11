//! The chat commands in a build without `agent-chat`: the endpoint is
//! always absent and every other command reports that chat is not built in.
//! Arguments keep the real commands' names, which are their invoke keys.

use serde::Deserialize;
use tauri::{Runtime, Webview};

use crate::desktop::main_webview::require_main_webview;

const REFUSAL: &str = "agent chat commands are restricted to Ticketry's main web view";
const UNAVAILABLE: &str = "agent chat is not part of this build";

pub(crate) struct AgentChatState;

impl AgentChatState {
    pub(crate) fn for_data_directory(_data_directory: &std::path::Path) -> Self {
        Self
    }

    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self
    }
}

/// Nothing to reset: this build has no chat views.
pub(crate) fn reset_agent_chat_for_page_load<R: tauri::Runtime>(_app: &tauri::AppHandle<R>) {}

/// Accepts the frame argument without reading it.
#[derive(Deserialize)]
pub(crate) struct IgnoredFrame {}

#[tauri::command]
pub(crate) async fn agent_chat_endpoint<R: Runtime>(
    webview: Webview<R>,
) -> Result<Option<()>, String> {
    require_main_webview(&webview, REFUSAL)?;
    Ok(None)
}

fn unavailable<R: Runtime>(webview: &Webview<R>) -> Result<(), String> {
    require_main_webview(webview, REFUSAL)?;
    Err(UNAVAILABLE.to_owned())
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_open_remote_in_t3<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_select<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
    selection: u64,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_place<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
    frame: IgnoredFrame,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_deselect<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
    selection: u64,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_set_overlay<R: Runtime>(
    webview: Webview<R>,
    open: bool,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_focus<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn agent_chat_close<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_host_restart<R: Runtime>(webview: Webview<R>) -> Result<(), String> {
    unavailable(&webview)
}

/// Accepts the route argument without reading it.
#[derive(Deserialize)]
pub(crate) struct IgnoredRoute {}

#[tauri::command]
pub(crate) async fn phone_access_read<R: Runtime>(webview: Webview<R>) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn phone_access_save_route<R: Runtime>(
    webview: Webview<R>,
    route: IgnoredRoute,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
pub(crate) async fn phone_pairing_create<R: Runtime>(webview: Webview<R>) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn phone_pairing_check<R: Runtime>(
    webview: Webview<R>,
    id: String,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn phone_pairing_withdraw<R: Runtime>(
    webview: Webview<R>,
    id: String,
) -> Result<(), String> {
    unavailable(&webview)
}

#[tauri::command]
#[allow(unused_variables)]
pub(crate) async fn phone_device_revoke<R: Runtime>(
    webview: Webview<R>,
    session_id: String,
) -> Result<(), String> {
    unavailable(&webview)
}

/// The install status here: no version or archive size, since this build
/// carries no pin.
fn unsupported_status() -> serde_json::Value {
    serde_json::json!({ "state": "unsupported" })
}

fn refused_unsupported<R: Runtime>(webview: &Webview<R>) -> Result<serde_json::Value, String> {
    require_main_webview(webview, REFUSAL)?;
    Ok(serde_json::json!({ "refused": "unsupported" }))
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install_status<R: Runtime>(
    webview: Webview<R>,
) -> Result<serde_json::Value, String> {
    require_main_webview(&webview, REFUSAL)?;
    Ok(unsupported_status())
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install<R: Runtime>(
    webview: Webview<R>,
) -> Result<serde_json::Value, String> {
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install_cancel<R: Runtime>(
    webview: Webview<R>,
) -> Result<serde_json::Value, String> {
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_host_install_from_file<R: Runtime>(
    webview: Webview<R>,
) -> Result<serde_json::Value, String> {
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_host_reinstall<R: Runtime>(
    webview: Webview<R>,
) -> Result<serde_json::Value, String> {
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_read<R: Runtime>(
    webview: Webview<R>,
) -> Result<serde_json::Value, String> {
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_connect<R: Runtime>(
    webview: Webview<R>,
    link: String,
) -> Result<serde_json::Value, String> {
    let _ = link;
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_set_mode<R: Runtime>(
    webview: Webview<R>,
    mode: String,
    environment_id: Option<String>,
) -> Result<serde_json::Value, String> {
    let _ = (mode, environment_id);
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_disconnect<R: Runtime>(
    webview: Webview<R>,
    environment_id: Option<String>,
) -> Result<serde_json::Value, String> {
    let _ = environment_id;
    refused_unsupported(&webview)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_check<R: Runtime>(
    webview: Webview<R>,
    environment_id: Option<String>,
) -> Result<serde_json::Value, String> {
    let _ = environment_id;
    refused_unsupported(&webview)
}

#[cfg(test)]
mod unavailable_install_tests {
    use serde_json::{json, Value};

    use super::*;
    use crate::desktop::child_webview_harness::{app_with_chat_child, invoke};

    #[test]
    fn unavailable_install_commands_answer_unsupported_to_the_main_page_only() {
        let app = app_with_chat_child(
            |builder| builder,
            tauri::generate_handler![
                agent_chat_host_install_status,
                agent_chat_host_install,
                agent_chat_host_install_cancel,
                agent_chat_host_install_from_file,
                agent_chat_host_reinstall,
            ],
        );
        assert_eq!(
            invoke(&app.main, "agent_chat_host_install_status", Value::Null),
            Ok(json!({ "state": "unsupported" }))
        );
        for command in [
            "agent_chat_host_install",
            "agent_chat_host_install_cancel",
            "agent_chat_host_install_from_file",
            "agent_chat_host_reinstall",
        ] {
            assert_eq!(
                invoke(&app.main, command, Value::Null),
                Ok(json!({ "refused": "unsupported" })),
                "{command}"
            );
        }
        for command in [
            "agent_chat_host_install_status",
            "agent_chat_host_reinstall",
        ] {
            let refusal = invoke(&app.chat, command, Value::Null).expect_err(command);
            assert!(refusal.contains(REFUSAL), "{command}: {refusal}");
        }
    }
}

#[cfg(test)]
mod unavailable_phone_tests {
    use serde_json::{json, Value};

    use super::*;
    use crate::desktop::child_webview_harness::{app_with_chat_child, invoke};

    #[test]
    fn unavailable_phone_commands_answer_not_built_to_the_main_page_only() {
        let app = app_with_chat_child(
            |builder| builder,
            tauri::generate_handler![
                phone_access_read,
                phone_access_save_route,
                phone_pairing_create,
                phone_pairing_check,
                phone_pairing_withdraw,
                phone_device_revoke,
            ],
        );
        for (command, arguments) in [
            ("phone_access_read", Value::Null),
            (
                "phone_access_save_route",
                json!({"route": {"kind": "address", "origin": "https://h.example"}}),
            ),
            ("phone_pairing_create", Value::Null),
            ("phone_pairing_check", json!({"id": "p"})),
            ("phone_pairing_withdraw", json!({"id": "p"})),
            ("phone_device_revoke", json!({"sessionId": "s"})),
        ] {
            let error = invoke(&app.main, command, arguments.clone()).expect_err(command);
            assert!(error.contains(UNAVAILABLE), "{command}: {error}");
            let refusal = invoke(&app.chat, command, arguments).expect_err(command);
            assert!(refusal.contains(REFUSAL), "{command}: {refusal}");
        }
    }
}

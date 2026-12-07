//! The chat commands in a build without `agent-chat-dev`: the endpoint is
//! always absent and every other command reports that chat is not built in.
//! Arguments keep the real commands' names, which are their invoke keys.

use serde::Deserialize;
use tauri::{Runtime, Webview};

use crate::desktop::main_webview::require_main_webview;

const REFUSAL: &str = "agent chat commands are restricted to Ticketry's main web view";
const UNAVAILABLE: &str = "agent chat is not part of this build";

pub(crate) struct AgentChatState;

impl AgentChatState {
    pub(crate) fn from_environment() -> Self {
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

//! Chat tab commands, modelled on the native terminal placement commands.
//!
//! Every command first refuses any caller but Ticketry's main page, then
//! delegates to [`control`](super::control). The thread a view loads comes from
//! the development endpoint's run map, never from the caller. Frames are
//! logical CSS pixels in the main page's coordinates, the same shape and
//! validation as `native_terminal_set_frame`.

use tauri::{Manager, Runtime, State, Webview};
use ticketry_chat_host::PublicChatEndpoint;

use super::control;
use super::phone_connect_cache::PhoneConnectCache;
use super::state::AgentChatState;
use crate::desktop::chat_host_runtime::{restart_chat_host, NO_CHAT_HOST};
use crate::desktop::main_webview::require_main_webview;
use crate::desktop::service_state::DesktopServiceState;
use crate::native_terminal::frames::NativeTerminalFrame;

const REFUSAL: &str = "agent chat commands are restricted to Ticketry's main web view";

/// The endpoint's public view (origin, environment, run-to-thread map), or
/// `None` when this launch has no development endpoint.
#[tauri::command]
pub(crate) async fn agent_chat_endpoint<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
) -> Result<Option<PublicChatEndpoint>, String> {
    require_main_webview(&webview, REFUSAL)?;
    Ok(state.endpoint().map(|endpoint| endpoint.public_view()))
}

#[tauri::command]
pub(crate) async fn agent_chat_select<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
    selection: u64,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    control::select(webview.app_handle(), &run_id, selection).await
}

#[tauri::command]
pub(crate) async fn agent_chat_open_remote_in_t3<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    crate::desktop::board_chat::open_external(webview.app_handle(), &run_id).await
}

#[tauri::command]
pub(crate) async fn agent_chat_place<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
    frame: NativeTerminalFrame,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    control::place(webview.app_handle(), &run_id, frame)
}

#[tauri::command]
pub(crate) async fn agent_chat_deselect<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
    selection: u64,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    control::deselect(webview.app_handle(), &run_id, selection)
}

#[tauri::command]
pub(crate) async fn agent_chat_set_overlay<R: Runtime>(
    webview: Webview<R>,
    open: bool,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    control::set_overlay(webview.app_handle(), open).await
}

#[tauri::command]
pub(crate) async fn agent_chat_focus<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    control::focus(webview.app_handle(), &run_id)
}

#[tauri::command]
pub(crate) async fn agent_chat_close<R: Runtime>(
    webview: Webview<R>,
    run_id: String,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    control::close(webview.app_handle(), &run_id);
    Ok(())
}

/// Retry for the supervised chat host: brings it up again now and clears any
/// give-up. An owned sidecar is stopped first; over a version mismatch, the
/// server in this profile's T3 home is replaced once verified as Ticketry's.
#[tauri::command]
pub(crate) async fn agent_chat_host_restart<R: Runtime>(webview: Webview<R>) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    // The T3 Connect status read before a restart says nothing after it.
    if let Some(cache) = webview.app_handle().try_state::<PhoneConnectCache>() {
        cache.invalidate();
    }
    let state = webview
        .app_handle()
        .try_state::<DesktopServiceState>()
        .ok_or_else(|| NO_CHAT_HOST.to_owned())?;
    restart_chat_host(&state)
}

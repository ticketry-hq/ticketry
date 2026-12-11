//! Main-webview commands for independent chat connections and the local default.

use tauri::{Emitter, Manager, Runtime, Webview};
use ticketry_chat_host::ServerMode;

use super::AgentChatState;
use super::control::{close_environment_views, close_views_for_other_board_sources};
use super::key_monitor::data_store_supported;
use super::store::clear_chat_store;
use crate::desktop::attached_chat_host::{start_attached_environment, stop_attached_environment};
use crate::desktop::chat_server_choice::{ServerAnswer, ServerRefusal, server_scene};
use crate::desktop::main_webview::require_main_webview;
use crate::desktop::service_state::DesktopServiceState;

const SERVER_REFUSAL: &str = "chat server commands are restricted to Ticketry's main web view";

fn not_started() -> ServerAnswer {
    ServerAnswer::Refused(ServerRefusal {
        refused: "notStarted",
        message: "The chat host has not started yet.".to_owned(),
        blocking: None,
    })
}

#[tauri::command]
pub(crate) async fn agent_chat_server_read<R: Runtime>(
    webview: Webview<R>,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    Ok(match server_scene(webview.app_handle()) {
        Some(scene) => ServerAnswer::State(scene.read().await),
        None => not_started(),
    })
}

#[tauri::command]
pub(crate) async fn agent_chat_server_connect<R: Runtime>(
    webview: Webview<R>,
    link: String,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    let app = webview.app_handle();
    let state = app.state::<DesktopServiceState>();
    let _edit = state.chat_device_edit.lock().await;
    let Some(config) = server_scene(webview.app_handle()) else {
        return Ok(not_started());
    };
    let connection = match config.connect(&link).await {
        Ok(connection) => connection,
        Err(refusal) => return Ok(refusal),
    };
    let inputs = state
        .chat_host_start
        .lock()
        .expect("chat startup lock poisoned")
        .clone();
    if let Some(inputs) = inputs {
        start_attached_environment(
            app,
            &inputs,
            &connection.environment_id,
            connection.connected_at,
        );
    }
    let scene = server_scene(app).unwrap_or(config);
    if let Err(error) = scene.remember_initial_attached_default() {
        eprintln!("[chat-host] could not remember the first attached chat device: {error}");
    }
    let _ = app.emit("chat-devices-changed", ());
    Ok(ServerAnswer::State(scene.read().await))
}

#[tauri::command]
pub(crate) async fn agent_chat_server_set_mode<R: Runtime>(
    webview: Webview<R>,
    mode: ServerMode,
    environment_id: Option<String>,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    let app = webview.app_handle();
    let state = app.state::<DesktopServiceState>();
    let _edit = state.chat_device_edit.lock().await;
    let Some(scene) = server_scene(webview.app_handle()) else {
        return Ok(not_started());
    };
    let answer = scene.set_mode(mode, environment_id.as_deref()).await;
    if let ServerAnswer::State(device) = &answer {
        close_views_for_other_board_sources(app, device.default_environment_id.as_deref());
        let _ = app.emit("chat-devices-changed", ());
    }
    Ok(answer)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_check<R: Runtime>(
    webview: Webview<R>,
    environment_id: Option<String>,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    Ok(match server_scene(webview.app_handle()) {
        Some(scene) => scene.check(environment_id.as_deref()).await,
        None => not_started(),
    })
}

#[tauri::command]
pub(crate) async fn agent_chat_server_disconnect<R: Runtime>(
    webview: Webview<R>,
    environment_id: Option<String>,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    let app = webview.app_handle();
    let state = app.state::<DesktopServiceState>();
    let _edit = state.chat_device_edit.lock().await;
    let Some(scene) = server_scene(webview.app_handle()) else {
        return Ok(not_started());
    };
    let connection = scene.connection(environment_id.as_deref());
    let answer = scene.disconnect(environment_id.as_deref()).await;
    if let (ServerAnswer::Disconnected { .. }, Some(connection)) = (&answer, connection) {
        close_environment_views(app, &connection.environment_id);
        stop_attached_environment(&state, &connection.environment_id).await;
        if data_store_supported() {
            let store = app
                .state::<AgentChatState>()
                .data_store_identifier(&connection.environment_id);
            if let Err(error) = clear_chat_store(app, store).await {
                eprintln!("[chat-host] could not clear the disconnected view's session: {error}");
            }
        }
        let _ = app.emit("chat-devices-changed", ());
    }
    Ok(answer)
}

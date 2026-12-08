//! The Settings chat-server commands (plan S6): read, Connect, set the
//! mode, Disconnect. Each refuses any caller but Ticketry's main page and
//! answers a page-facing value (`ServerAnswer`) with no secret field. The
//! decisions live in `desktop/chat_server_choice.rs`.

use tauri::{Manager, Runtime, Webview};
use ticketry_chat_host::ServerMode;

use super::control::reset_for_page_load;
use super::key_monitor::data_store_supported;
use super::view_builder::CHAT_DATA_STORE;
use super::AgentChatState;
use crate::desktop::chat_server_choice::{ServerAnswer, ServerRefusal, ServerScene};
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

/// What the commands act on; `None` until startup saved its inputs.
fn scene<R: Runtime>(webview: &Webview<R>) -> Option<ServerScene> {
    let app = webview.app_handle();
    let state = app.try_state::<DesktopServiceState>()?;
    let inputs = state
        .chat_host_start
        .lock()
        .expect("chat host start lock poisoned")
        .clone()?;
    let scene = ServerScene {
        data_dir: inputs.data_directory,
        launch: app
            .try_state::<AgentChatState>()
            .map(|chat| chat.launch())
            .unwrap_or_default(),
        switch: state.chat_switch_pending.clone(),
        attached: state
            .attached_host
            .lock()
            .expect("attached host lock poisoned")
            .clone(),
        supervisor: state
            .chat_host
            .lock()
            .expect("chat host lock poisoned")
            .clone(),
        database: Some(inputs.database),
    };
    Some(scene)
}

#[tauri::command]
pub(crate) async fn agent_chat_server_read<R: Runtime>(
    webview: Webview<R>,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    Ok(match scene(&webview) {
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
    Ok(match scene(&webview) {
        Some(scene) => scene.connect(&link).await,
        None => not_started(),
    })
}

#[tauri::command]
pub(crate) async fn agent_chat_server_set_mode<R: Runtime>(
    webview: Webview<R>,
    mode: ServerMode,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    Ok(match scene(&webview) {
        Some(scene) => scene.set_mode(mode).await,
        None => not_started(),
    })
}

/// Disconnects, then closes the chat views and clears their cookies, so no
/// view keeps a session on the server just forgotten.
#[tauri::command]
pub(crate) async fn agent_chat_server_disconnect<R: Runtime>(
    webview: Webview<R>,
) -> Result<ServerAnswer, String> {
    require_main_webview(&webview, SERVER_REFUSAL)?;
    let Some(scene) = scene(&webview) else {
        return Ok(not_started());
    };
    let answer = scene.disconnect().await;
    if matches!(answer, ServerAnswer::Disconnected { .. }) {
        let app = webview.app_handle();
        reset_for_page_load(app);
        if data_store_supported() {
            let _ = app.remove_data_store(CHAT_DATA_STORE).await;
        }
    }
    Ok(answer)
}

//! Chat tab commands, modelled on the native terminal placement commands.
//!
//! Every command first refuses any caller but Ticketry's main page. The thread
//! a view loads comes from the development endpoint's run map, never from the
//! caller. Frames are logical CSS pixels in the main page's coordinates, the
//! same shape and validation as `native_terminal_set_frame`.

use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Runtime, State, Webview};
use ticketry_chat_host::PublicChatEndpoint;

use super::key_monitor;
use super::route_guard::{emit_state, wake_guard};
use super::state::AgentChatState;
use super::view_builder::build_chat_view;
use super::views::ChatTabState;
use crate::desktop::main_webview::{require_main_webview, MAIN_WEBVIEW_LABEL};
use crate::native_terminal::frames::{validate_frame, NativeTerminalFrame};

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

/// Selects a run's chat: hides every other chat view, creates this one if
/// needed and asks the guard for a sample now. A stale selection does nothing.
#[tauri::command]
pub(crate) async fn agent_chat_select<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
    run_id: String,
    selection: u64,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    let app = webview.app_handle().clone();
    let endpoint = state
        .endpoint()
        .ok_or_else(|| "agent chat is not configured for this launch".to_owned())?;
    let thread_id = endpoint
        .thread_for_run(&run_id)
        .ok_or_else(|| "this run has no chat thread".to_owned())?
        .to_owned();
    let Some(outcome) = state.views().select(&run_id, &thread_id, selection) else {
        return Ok(());
    };
    for label in &outcome.hide {
        if let Some(view) = app.get_webview(label) {
            let _ = view.hide();
        }
    }
    for label in &outcome.evict {
        close_view(&app, &state, label);
    }
    if let Some(label) = &outcome.create {
        match build_chat_view(&app, label, &endpoint, &thread_id).await {
            Ok(view) => key_monitor::register_chat_view(&app, &view).await,
            Err(error) => {
                state.views().remove(&run_id);
                return Err(error);
            }
        }
    }
    let current = state
        .views()
        .view_for_run(&run_id)
        .map_or(ChatTabState::Loading, |view| view.state);
    emit_state(&app, &run_id, selection, current);
    wake_guard(&app);
    Ok(())
}

/// Stores the frame for the run's chat and moves the view if it is shown.
#[tauri::command]
pub(crate) async fn agent_chat_place<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
    run_id: String,
    frame: NativeTerminalFrame,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    validate_frame(
        frame.x,
        frame.y,
        frame.width,
        frame.height,
        frame.viewport_width,
        frame.viewport_height,
    )?;
    let bounds = Rect {
        position: LogicalPosition::new(frame.x, frame.y).into(),
        size: LogicalSize::new(frame.width, frame.height).into(),
    };
    let shown = state.views().place(&run_id, frame);
    if let Some(label) = shown {
        if let Some(view) = webview.app_handle().get_webview(&label) {
            view.set_bounds(bounds).map_err(|error| error.to_string())?;
        }
    } else {
        wake_guard(webview.app_handle());
    }
    Ok(())
}

/// Hides the run's chat at once if `selection` is still the current selection.
#[tauri::command]
pub(crate) async fn agent_chat_deselect<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
    run_id: String,
    selection: u64,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    let hidden = state.views().deselect(&run_id, selection);
    if let Some(view) = hidden.and_then(|label| webview.app_handle().get_webview(&label)) {
        view.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A Ticketry overlay opened (`true`) or the last one closed (`false`).
/// Opening hides the chat at once and remembers whether it held the keyboard;
/// closing lets the guard show it again and returns the keyboard to it.
#[tauri::command]
pub(crate) async fn agent_chat_set_overlay<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
    open: bool,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    let app = webview.app_handle().clone();
    if !open {
        state.views().overlay_open = false;
        wake_guard(&app);
        return Ok(());
    }
    let shown = {
        let mut views = state.views();
        let was_open = std::mem::replace(&mut views.overlay_open, true);
        let shown = views
            .selected_view()
            .filter(|view| view.shown)
            .map(|view| view.label.clone());
        if was_open {
            None
        } else {
            shown
        }
    };
    let Some(label) = shown else {
        return Ok(());
    };
    if let Some(view) = app.get_webview(&label) {
        let had_keyboard = key_monitor::holds_keyboard(&view).await;
        state.views().refocus_after_overlay = had_keyboard;
        state.views().mark_shown(&label, false);
        view.hide().map_err(|error| error.to_string())?;
        if had_keyboard {
            if let Some(main) = app.get_webview(MAIN_WEBVIEW_LABEL) {
                let _ = main.set_focus();
            }
        }
    }
    Ok(())
}

/// Gives the keyboard to the run's chat when it is the one shown.
#[tauri::command]
pub(crate) async fn agent_chat_focus<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
    run_id: String,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    let shown = state
        .views()
        .selected_view()
        .filter(|view| view.shown && view.run_id == run_id)
        .map(|view| view.label.clone());
    if let Some(view) = shown.and_then(|label| webview.app_handle().get_webview(&label)) {
        view.set_focus().map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Closes the run's chat view. Selecting the run again builds a fresh one.
#[tauri::command]
pub(crate) async fn agent_chat_close<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentChatState>,
    run_id: String,
) -> Result<(), String> {
    require_main_webview(&webview, REFUSAL)?;
    let removed = state.views().remove(&run_id);
    if let Some(label) = removed {
        close_view(webview.app_handle(), &state, &label);
    }
    Ok(())
}

fn close_view<R: Runtime>(app: &AppHandle<R>, state: &AgentChatState, label: &str) {
    key_monitor::forget_chat_view(app, state, label);
    if let Some(view) = app.get_webview(label) {
        let _ = view.close();
    }
}

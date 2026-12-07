//! What each chat command does once the caller is known to be Ticketry's main
//! page. The commands gate and delegate here; the acceptance driver calls the
//! same functions.
//!
//! Every show, hide and move of a chat view is sent while the registry lock is
//! held. Off AppKit's main thread those Tauri calls only post a message, so the
//! order AppKit applies them in is the order the registry changed in, and a
//! show decided for an older selection can never land after the hide that
//! replaced it.

use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Runtime, Webview};

use super::key_monitor;
use super::route_guard::{emit_state, wake_guard};
use super::state::AgentChatState;
use super::view_builder::build_chat_view;
use super::views::ChatTabState;
use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;
use crate::native_terminal::frames::{validate_frame, NativeTerminalFrame};

pub(crate) fn frame_bounds(frame: NativeTerminalFrame) -> Rect {
    Rect {
        position: LogicalPosition::new(frame.x, frame.y).into(),
        size: LogicalSize::new(frame.width, frame.height).into(),
    }
}

/// Selects a run's chat: hides every other chat view, creates this one if
/// needed and asks the guard for a sample now. A stale selection does nothing.
pub(crate) async fn select<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    selection: u64,
) -> Result<(), String> {
    let state = app.state::<AgentChatState>();
    let endpoint = state
        .endpoint()
        .ok_or_else(|| "agent chat is not configured for this launch".to_owned())?;
    let thread_id = endpoint
        .thread_for_run(run_id)
        .ok_or_else(|| "this run has no chat thread".to_owned())?
        .to_owned();
    let outcome = {
        let mut views = state.views();
        let Some(outcome) = views.select(run_id, &thread_id, selection) else {
            return Ok(());
        };
        for label in &outcome.hide {
            if let Some(view) = app.get_webview(label) {
                let _ = view.hide();
            }
        }
        outcome
    };
    for label in &outcome.evict {
        close_view(app, &state, label);
    }
    if let Some(label) = &outcome.create {
        match build_chat_view(app, label, &endpoint, &thread_id).await {
            // Closed or evicted while it was being built: nothing owns it now.
            Ok(view) if state.views().view(label).is_none() => {
                let _ = view.close();
                return Ok(());
            }
            Ok(view) => key_monitor::register_chat_view(app, &view).await,
            Err(error) => {
                state.views().remove_label(label);
                return Err(error);
            }
        }
    }
    let current = state
        .views()
        .view_for_run(run_id)
        .map_or(ChatTabState::Loading, |view| view.state);
    emit_state(app, run_id, selection, current);
    wake_guard(app);
    Ok(())
}

/// Stores the frame for the run's chat and moves the view if it is shown.
pub(crate) fn place<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    frame: NativeTerminalFrame,
) -> Result<(), String> {
    validate_frame(
        frame.x,
        frame.y,
        frame.width,
        frame.height,
        frame.viewport_width,
        frame.viewport_height,
    )?;
    let state = app.state::<AgentChatState>();
    let mut views = state.views();
    match views.place(run_id, frame) {
        Some(label) => {
            if let Some(view) = app.get_webview(&label) {
                view.set_bounds(frame_bounds(frame))
                    .map_err(|error| error.to_string())?;
            }
        }
        None => {
            drop(views);
            wake_guard(app);
        }
    }
    Ok(())
}

/// Hides the run's chat at once if `selection` is still the current selection.
pub(crate) fn deselect<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    selection: u64,
) -> Result<(), String> {
    let state = app.state::<AgentChatState>();
    let mut views = state.views();
    if let Some(view) = views
        .deselect(run_id, selection)
        .and_then(|label| app.get_webview(&label))
    {
        view.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A Ticketry overlay opened (`true`) or the last one closed (`false`).
/// Opening hides the chat at once and remembers whether it held the keyboard;
/// closing lets the guard show it again and returns the keyboard to it.
pub(crate) async fn set_overlay<R: Runtime>(app: &AppHandle<R>, open: bool) -> Result<(), String> {
    let state = app.state::<AgentChatState>();
    if !open {
        state.views().overlay_open = false;
        wake_guard(app);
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
    if let Some(view) = shown.and_then(|label| app.get_webview(&label)) {
        hide_returning_keyboard(app, &view).await;
    }
    Ok(())
}

/// Hides a shown chat view. If it held the keyboard, the keyboard goes back to
/// the main page and the view is remembered so it takes the keyboard again
/// when it is next shown for the same selection.
pub(crate) async fn hide_returning_keyboard<R: Runtime>(app: &AppHandle<R>, view: &Webview<R>) {
    let had_keyboard = key_monitor::holds_keyboard(view).await;
    let state = app.state::<AgentChatState>();
    let mut views = state.views();
    let label = view.label();
    if !views.view(label).is_some_and(|chat| chat.shown) {
        return;
    }
    views.mark_shown(label, false);
    let _ = view.hide();
    if had_keyboard {
        views.refocus_label = Some(label.to_owned());
        if let Some(main) = app.get_webview(MAIN_WEBVIEW_LABEL) {
            let _ = main.set_focus();
        }
    }
}

/// Gives the keyboard to the run's chat when it is the one shown.
pub(crate) fn focus<R: Runtime>(app: &AppHandle<R>, run_id: &str) -> Result<(), String> {
    let state = app.state::<AgentChatState>();
    let views = state.views();
    let shown = views
        .selected_view()
        .filter(|view| view.shown && view.run_id == run_id)
        .and_then(|view| app.get_webview(&view.label));
    if let Some(view) = shown {
        view.set_focus().map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Closes the run's chat view. Selecting the run again builds a fresh one.
pub(crate) fn close<R: Runtime>(app: &AppHandle<R>, run_id: &str) {
    let state = app.state::<AgentChatState>();
    let removed = state.views().remove(run_id);
    if let Some(label) = removed {
        close_view(app, &state, &label);
    }
}

/// The main page started loading: its selection counter, overlays and tabs
/// are gone, so every chat view is closed and the registry starts over.
pub(crate) fn reset_for_page_load<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AgentChatState>() else {
        return;
    };
    let labels = state.views().reset();
    for label in &labels {
        close_view(app, &state, label);
    }
    // A running guard finds no selection and parks.
    state.wake.notify_one();
}

fn close_view<R: Runtime>(app: &AppHandle<R>, state: &AgentChatState, label: &str) {
    key_monitor::forget_chat_view(app, state, label);
    if let Some(view) = app.get_webview(label) {
        let _ = view.close();
    }
}

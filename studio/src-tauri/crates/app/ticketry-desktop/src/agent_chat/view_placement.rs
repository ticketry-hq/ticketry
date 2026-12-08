//! Moves a chat web view onto the rectangle Ticketry's main page measured.
//!
//! The page sends its chat body's `getBoundingClientRect` in CSS pixels. wry's
//! `set_bounds` flips that against the chat view's superview, which ignores the
//! title-bar inset of the main page and the page zoom, so the view sat a title
//! bar too high. `native/agent_chat_view_frame.m` maps the rectangle into the
//! main WKWebView's safe area exactly as the native terminal does.
//!
//! The frame is sent with `with_webview`, which travels on the same queue as
//! Tauri's show and hide: a frame sent before a show is applied before it, so
//! the view never appears at its old place.

use std::ffi::c_void;

use tauri::{AppHandle, Manager, Runtime, Webview};

use super::key_monitor::native_view;
use super::state::AgentChatState;
use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;
use crate::native_terminal::frames::NativeTerminalFrame;

extern "C" {
    #[allow(clippy::too_many_arguments)]
    fn muxed_chat_view_set_frame(
        chat_view: *mut c_void,
        main_view: *mut c_void,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> bool;
}

/// The main page's WKWebView, resolved once and kept: it lives as long as the
/// window, across page reloads. Resolved before any chat view is built, so a
/// frame or a show never waits for it while the registry lock is held.
pub(crate) async fn main_native_view<R: Runtime>(app: &AppHandle<R>) -> Option<usize> {
    let state = app.state::<AgentChatState>();
    if let Some(pointer) = state.main_native_view() {
        return Some(pointer);
    }
    let main = app.get_webview(MAIN_WEBVIEW_LABEL)?;
    let pointer = native_view(&main).await?;
    Some(state.remember_main_native_view(pointer))
}

/// Sends `frame` for `webview` to AppKit's main thread, in order with every
/// show and hide sent before or after it. Without a resolved main view the
/// helper uses the chat view's superview bounds as the viewport (not exact).
pub(crate) fn place_view<R: Runtime>(
    app: &AppHandle<R>,
    webview: &Webview<R>,
    frame: NativeTerminalFrame,
) -> Result<(), String> {
    let main = app
        .state::<AgentChatState>()
        .main_native_view()
        .unwrap_or(0);
    let NativeTerminalFrame {
        x,
        y,
        width,
        height,
        viewport_width,
        viewport_height,
    } = frame;
    webview
        .with_webview(move |platform| {
            let placed = unsafe {
                muxed_chat_view_set_frame(
                    platform.inner(),
                    main as *mut c_void,
                    x,
                    y,
                    width,
                    height,
                    viewport_width,
                    viewport_height,
                )
            };
            if !placed {
                eprintln!("[agent-chat] a chat view frame was not applied");
            }
        })
        .map_err(|error| error.to_string())
}

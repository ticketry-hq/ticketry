//! The main window's native visibility: hide on close, show on Dock reopen,
//! and the menu's Close Window request.
//!
//! Chat views are child web views of the main window. Tauri's
//! `get_webview_window` cannot find a window holding multiple web views, so
//! chat-enabled builds look up the native `Window` directly.

use tauri::{Manager, Runtime, Window};

use super::lifecycle::MAIN_WINDOW_LABEL;

/// The menu item that asks the main window to close, as its red button does.
pub(crate) const CLOSE_MAIN_WINDOW_MENU_ID: &str = "ticketry-close-main-window";

pub(crate) fn main_window<R: Runtime, M: Manager<R>>(manager: &M) -> Option<Window<R>> {
    #[cfg(any(feature = "agent-chat", test))]
    let window = manager.get_window(MAIN_WINDOW_LABEL);
    #[cfg(not(any(feature = "agent-chat", test)))]
    let window = manager
        .get_webview_window(MAIN_WINDOW_LABEL)
        .map(|webview| webview.as_ref().window());
    window
}

/// Hide the window and keep the process, as the background setting asks.
pub(crate) fn hide<R: Runtime, M: Manager<R>>(manager: &M) -> Result<(), String> {
    main_window(manager)
        .ok_or_else(|| "the main window is not open".to_owned())?
        .hide()
        .map_err(|error| error.to_string())
}

/// Bring the hidden window back, as a Dock click asks.
pub(crate) fn show<R: Runtime, M: Manager<R>>(manager: &M) -> Result<(), String> {
    let window = main_window(manager).ok_or_else(|| "the main window is not open".to_owned())?;
    window
        .show()
        .and_then(|()| window.set_focus())
        .map_err(|error| error.to_string())
}

/// Whether the main window exists and is hidden.
pub(crate) fn is_hidden<R: Runtime, M: Manager<R>>(manager: &M) -> bool {
    main_window(manager)
        .and_then(|window| window.is_visible().ok())
        .is_some_and(|visible| !visible)
}

/// Ask the main window to close. Tauri delivers this as the same close request
/// as the red button, so the background setting decides between hide and quit.
pub(crate) fn request_close<R: Runtime, M: Manager<R>>(manager: &M) -> Result<(), String> {
    main_window(manager)
        .ok_or_else(|| "the main window is not open".to_owned())?
        .close()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use tauri::Manager;

    use super::*;
    use crate::desktop::child_webview_harness::app_with_chat_child;

    #[test]
    fn the_main_window_is_found_while_a_chat_view_is_attached() {
        let views = app_with_chat_child(|builder| builder, |_| false);
        let app = views.main.app_handle().clone();
        // The trap this module exists for: with a chat child attached, the
        // main window is no longer a WebviewWindow.
        assert!(app.get_webview_window(MAIN_WINDOW_LABEL).is_none());
        let window = main_window(&app).expect("main window with a chat child");
        assert_eq!(window.label(), MAIN_WINDOW_LABEL);
        assert_eq!(window.webviews().len(), 2);
        hide(&app).expect("hide with a chat child");
        show(&app).expect("show with a chat child");
        request_close(&app).expect("close request with a chat child");
    }
}

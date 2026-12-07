//! The caller gate for host commands. Commands take the calling `tauri::Webview`
//! and serve Ticketry's own page only, never a chat web view that shares the
//! main window. `tauri::WebviewWindow` is not used as a command argument: once a
//! child web view is in the window, Tauri refuses to extract it for any caller,
//! the main page included.

use tauri::{Runtime, Webview};

pub(crate) use crate::desktop::lifecycle::MAIN_WEBVIEW_LABEL;

/// Refuses every caller except Ticketry's own page, with the command's message.
pub(crate) fn require_main_webview<R: Runtime>(
    webview: &Webview<R>,
    refusal: &str,
) -> Result<(), String> {
    if webview.label() == MAIN_WEBVIEW_LABEL {
        Ok(())
    } else {
        Err(refusal.to_owned())
    }
}

#[cfg(test)]
#[path = "main_webview_tests.rs"]
mod tests;

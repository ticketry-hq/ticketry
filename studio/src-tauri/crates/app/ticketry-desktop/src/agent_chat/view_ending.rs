//! Closes a chat web view together with the page in it.
//!
//! wry takes a closed view out of the window but keeps it, page and all, until
//! the app quits: each closed chat went on using its 125 to 320 MB.
//! `native/agent_chat_view_ending.m` ends the page.

use std::ffi::c_void;

use tauri::{Runtime, Webview};

/// Time for the page to save an unsent draft typed just before the close.
const PAGE_SAVE_SECONDS: f64 = 2.0;

extern "C" {
    fn muxed_chat_view_end_page(chat_view: *mut c_void, delay_seconds: f64);
}

/// Closes `view`. Its page ends shortly after it has left the window.
pub(super) fn close_with_page<R: Runtime>(view: &Webview<R>) -> tauri::Result<()> {
    // Sent before the close, on the same queue, while the view can be reached.
    let _ = view.with_webview(|platform| {
        // SAFETY: runs on AppKit's main thread with the live view; the helper
        // keeps its own reference until the page has ended.
        unsafe { muxed_chat_view_end_page(platform.inner(), PAGE_SAVE_SECONDS) }
    });
    view.close()
}

//! Shows the window once its page is painted.
//!
//! A web view paints white until its first page arrives, so the window starts
//! hidden (`visible: false` in `tauri.conf.json`).

use std::time::Duration;

use tauri::{Manager, Runtime};

/// A page that never finishes loading must still leave a window to close.
const LONGEST_WAIT: Duration = Duration::from_secs(8);

pub(crate) fn reveal<R: Runtime>(window: &tauri::Window<R>) {
    if !window.is_visible().unwrap_or(false) {
        let _ = window.show();
    }
}

pub(crate) fn reveal_eventually<R: Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LONGEST_WAIT).await;
        for window in app.webview_windows().values() {
            reveal(&window.as_ref().window());
        }
    });
}

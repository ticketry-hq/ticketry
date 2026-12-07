//! A chat web view added to the main window must not reach host commands, and
//! the main page must keep reaching them. These run on Tauri's mock runtime
//! with `unstable` (dev-dependency only) so `Window::add_child` exists.

use tauri::{Runtime, Webview};

use super::*;
use crate::desktop::child_webview_harness::{app_with_chat_child, invoke, ChildWebviews};

const REFUSAL: &str = "probe is restricted to the main web view";

#[tauri::command]
fn probe_webview<R: Runtime>(webview: Webview<R>) -> Result<String, String> {
    require_main_webview(&webview, REFUSAL)?;
    Ok(webview.label().to_owned())
}

#[tauri::command]
fn probe_webview_window<R: Runtime>(window: tauri::WebviewWindow<R>) -> String {
    window.label().to_owned()
}

fn probes() -> ChildWebviews {
    app_with_chat_child(
        |builder| builder,
        tauri::generate_handler![probe_webview, probe_webview_window],
    )
}

#[test]
fn the_main_page_keeps_its_commands_with_a_chat_view_in_the_window() {
    let views = probes();
    assert_eq!(
        invoke(&views.main, "probe_webview", serde_json::Value::Null),
        Ok(serde_json::json!("main"))
    );
}

#[test]
fn a_chat_view_in_the_main_window_is_refused() {
    let views = probes();
    let refusal = invoke(&views.chat, "probe_webview", serde_json::Value::Null)
        .expect_err("chat view refused");
    assert!(refusal.contains(REFUSAL), "{refusal}");
}

/// Why the commands moved: a `WebviewWindow` argument fails for every caller,
/// the main page included, once the window holds a second web view.
#[test]
fn webview_window_arguments_fail_once_a_child_view_exists() {
    let views = probes();
    let error = invoke(&views.main, "probe_webview_window", serde_json::Value::Null)
        .expect_err("extraction fails");
    assert!(error.contains("not a WebviewWindow"), "{error}");
}

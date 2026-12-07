//! A chat web view added to the main window must not reach host commands, and
//! the main page must keep reaching them. These run on Tauri's mock runtime
//! with `unstable` (dev-dependency only) so `Window::add_child` exists.

use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};
use tauri::webview::{InvokeRequest, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{App, LogicalPosition, LogicalSize, Runtime, Webview, WebviewUrl};

use super::*;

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

fn app_with_chat_child() -> (App<MockRuntime>, Webview<MockRuntime>, Webview<MockRuntime>) {
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![probe_webview, probe_webview_window])
        .build(mock_context(noop_assets()))
        .expect("mock desktop application");
    let window = WindowBuilder::new(&app, MAIN_WEBVIEW_LABEL)
        .build()
        .expect("main window");
    let size = LogicalSize::new(800.0, 600.0);
    let main = window
        .add_child(
            WebviewBuilder::new(MAIN_WEBVIEW_LABEL, WebviewUrl::default()),
            LogicalPosition::new(0.0, 0.0),
            size,
        )
        .expect("main web view");
    let chat = window
        .add_child(
            WebviewBuilder::new(
                "t3-chat-probe",
                WebviewUrl::External("http://127.0.0.1:47313/".parse().unwrap()),
            ),
            LogicalPosition::new(0.0, 40.0),
            size,
        )
        .expect("chat web view");
    (app, main, chat)
}

/// `get_ipc_response` takes `AsRef<Webview>`, which only `WebviewWindow` implements.
struct Caller<'a>(&'a Webview<MockRuntime>);

impl AsRef<Webview<MockRuntime>> for Caller<'_> {
    fn as_ref(&self) -> &Webview<MockRuntime> {
        self.0
    }
}

fn invoke(webview: &Webview<MockRuntime>, command: &str) -> Result<serde_json::Value, String> {
    get_ipc_response(
        &Caller(webview),
        InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::default(),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize::<serde_json::Value>().unwrap())
    .map_err(|error| error.to_string())
}

#[test]
fn the_main_page_keeps_its_commands_with_a_chat_view_in_the_window() {
    let (_app, main, _chat) = app_with_chat_child();
    assert_eq!(invoke(&main, "probe_webview"), Ok(serde_json::json!("main")));
}

#[test]
fn a_chat_view_in_the_main_window_is_refused() {
    let (_app, _main, chat) = app_with_chat_child();
    let refusal = invoke(&chat, "probe_webview").expect_err("chat view refused");
    assert!(refusal.contains(REFUSAL), "{refusal}");
}

/// Why the commands moved: a `WebviewWindow` argument fails for every caller,
/// the main page included, once the window holds a second web view.
#[test]
fn webview_window_arguments_fail_once_a_child_view_exists() {
    let (_app, main, _chat) = app_with_chat_child();
    let error = invoke(&main, "probe_webview_window").expect_err("extraction fails");
    assert!(error.contains("not a WebviewWindow"), "{error}");
}

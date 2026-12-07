//! Test harness: Tauri's mock runtime with Ticketry's main page and one chat
//! web view as children of the main window, and an invoke helper that calls a
//! command as either of them. `tauri/unstable` (dev-dependency) gives
//! `Window::add_child`.

use tauri::http::HeaderMap;
use tauri::ipc::{CallbackFn, Invoke, InvokeBody, InvokeResponseBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::{InvokeRequest, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{App, Builder, LogicalPosition, LogicalSize, Webview, WebviewUrl};

use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;

pub(crate) const CHAT_PROBE_LABEL: &str = "agent-chat-probe";

pub(crate) struct ChildWebviews {
    /// Held so the mock app outlives the web views.
    _app: App<MockRuntime>,
    pub(crate) main: Webview<MockRuntime>,
    pub(crate) chat: Webview<MockRuntime>,
}

/// Builds the app from `configure` (handlers and managed state), then the
/// main window with the main page and a chat view on the T3 origin.
pub(crate) fn app_with_chat_child<H>(
    configure: impl FnOnce(Builder<MockRuntime>) -> Builder<MockRuntime>,
    handler: H,
) -> ChildWebviews
where
    H: Fn(Invoke<MockRuntime>) -> bool + Send + Sync + 'static,
{
    let app = configure(mock_builder())
        .invoke_handler(handler)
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
                CHAT_PROBE_LABEL,
                WebviewUrl::External("http://127.0.0.1:47313/".parse().unwrap()),
            ),
            LogicalPosition::new(0.0, 40.0),
            size,
        )
        .expect("chat web view");
    ChildWebviews {
        _app: app,
        main,
        chat,
    }
}

/// `get_ipc_response` takes `AsRef<Webview>`, which only `WebviewWindow` implements.
struct Caller<'a>(&'a Webview<MockRuntime>);

impl AsRef<Webview<MockRuntime>> for Caller<'_> {
    fn as_ref(&self) -> &Webview<MockRuntime> {
        self.0
    }
}

/// Invokes `command` as `webview` with JSON arguments (`null` for none).
pub(crate) fn invoke(
    webview: &Webview<MockRuntime>,
    command: &str,
    arguments: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let body = if arguments.is_null() {
        InvokeBody::default()
    } else {
        InvokeBody::Json(arguments)
    };
    invoke_raw(webview, command, body, HeaderMap::new())
        .map(|body| body.deserialize::<serde_json::Value>().unwrap())
}

/// Invokes `command` as `webview` with a raw body and headers; the response
/// body is returned as sent, JSON or bytes.
pub(crate) fn invoke_raw(
    webview: &Webview<MockRuntime>,
    command: &str,
    body: InvokeBody,
    headers: HeaderMap,
) -> Result<InvokeResponseBody, String> {
    get_ipc_response(
        &Caller(webview),
        InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body,
            headers,
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map_err(|error| error.to_string())
}

//! Builds one chat web view as a child of the main window.
//!
//! T3's thread page loads at `/<environment>/<thread>` with two document-start
//! scripts: the Phase 0 chrome and key filter, then the route lock with this
//! endpoint's environment id. Navigation stays on the sidecar's origin; a page
//! that opens a window sends http(s) links to the system browser instead. The
//! view keeps its own named data store, so T3's cookie never shares the jar of
//! Ticketry's own 127.0.0.1 pages. It is created hidden: only the route guard
//! shows it.

use std::sync::Arc;
use std::time::Duration;

use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, Url, Webview, WebviewBuilder,
    WebviewUrl,
};
use tauri_plugin_opener::OpenerExt;
use ticketry_chat_host::{ChatEndpoint, PairingToken};

use crate::desktop::lifecycle::MAIN_WINDOW_LABEL;

const CHROME_SCRIPT: &str =
    include_str!("../../../../../native/agent-chat/t3-chat-init.t3-0.1.14.js");
const ROUTE_LOCK_SCRIPT: &str =
    include_str!("../../../../../native/agent-chat/t3-chat-route-lock.js");

/// The chat views' own WKWebsiteDataStore (macOS 14 and later).
pub(crate) const CHAT_DATA_STORE: [u8; 16] = [
    0x7c, 0x3e, 0x51, 0x0a, 0x9d, 0x42, 0x4b, 0x1f, 0x8e, 0x6a, 0x2d, 0x93, 0x05, 0xc1, 0x77, 0xe4,
];

/// The route lock with the environment id spliced in as a JSON string.
pub(crate) fn route_lock_script(environment_id: &str) -> String {
    let literal = serde_json::to_string(environment_id).expect("a string serializes");
    ROUTE_LOCK_SCRIPT.replace("__ENV__", &literal)
}

/// The thread's page; with a token, the one-time sign-in fragment T3 reads on `/pair`.
pub(crate) fn thread_url(
    endpoint: &dyn ChatEndpoint,
    thread_id: &str,
    token: Option<&PairingToken>,
) -> Result<Url, String> {
    let mut url = format!("{}{}", endpoint.origin(), endpoint.thread_path(thread_id));
    if let Some(token) = token {
        url.push_str("#token=");
        url.push_str(&token.expose_for_url_fragment());
    }
    Url::parse(&url).map_err(|_| "the chat thread address is not a valid URL".to_owned())
}

pub(crate) async fn build_chat_view<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    endpoint: Arc<dyn ChatEndpoint>,
    thread_id: &str,
) -> Result<Webview<R>, String> {
    let window = app
        .get_window(MAIN_WINDOW_LABEL)
        .ok_or_else(|| "the main window is not open".to_owned())?;
    let url = thread_url(endpoint.as_ref(), thread_id, None)?;
    let environment_id = endpoint.environment_id().to_owned();
    let navigation = endpoint;
    let opener = app.clone();
    let builder = WebviewBuilder::new(label, WebviewUrl::External(url))
        .initialization_script(CHROME_SCRIPT)
        .initialization_script(route_lock_script(&environment_id))
        .on_navigation(move |url| {
            url.as_str() == "about:blank" || navigation.is_on_origin(url.as_str())
        })
        .on_new_window(move |url, _features| {
            if matches!(url.scheme(), "http" | "https") {
                let _ = opener.opener().open_url(url.as_str(), None::<&str>);
            }
            NewWindowResponse::Deny
        })
        .data_store_identifier(CHAT_DATA_STORE)
        .focused(false);
    // add_child runs on AppKit's main thread, as the Phase 0C spike did.
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let main_window = window.clone();
    app.run_on_main_thread(move || {
        let created = main_window
            .add_child(
                builder,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1.0, 1.0),
            )
            .and_then(|webview| webview.hide().map(|()| webview));
        // The caller gave up waiting (timeout): close the view nobody owns.
        if let Err(Ok(orphan)) = sender.send(created) {
            let _ = orphan.close();
        }
    })
    .map_err(|error| error.to_string())?;
    tokio::time::timeout(Duration::from_secs(5), receiver)
        .await
        .map_err(|_| "timed out creating the chat web view".to_owned())?
        .map_err(|_| "the chat web view was not created".to_owned())?
        .map_err(|error| format!("the chat web view could not be created: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_route_lock_receives_a_json_string() {
        let script = route_lock_script("env-\"1\"");
        assert!(script.contains(r#"var ENV = "env-\"1\"";"#), "{script}");
        assert!(!script.contains("__ENV__"));
    }

    #[test]
    fn the_init_scripts_are_the_pinned_files() {
        assert!(CHROME_SCRIPT.contains("t3@0.1.14"));
        assert!(!CHROME_SCRIPT.contains("desktopBridge ="));
        assert!(ROUTE_LOCK_SCRIPT.contains("window.__ticketryRoute"));
    }

    #[test]
    fn the_data_store_is_a_fixed_identifier() {
        assert_ne!(CHAT_DATA_STORE, [0; 16]);
    }
}

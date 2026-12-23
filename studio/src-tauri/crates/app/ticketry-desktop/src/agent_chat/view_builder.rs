//! Builds one chat web view as a child of the main window.
//!
//! T3's thread page loads at `/<environment>/<thread>` with three document-start
//! scripts: the Phase 0 chrome and key filter, the route lock with this
//! endpoint's environment id, then the reading position, which a chat closed as
//! unused goes back to. Navigation stays on the sidecar's origin; a page
//! that opens a window sends http(s) links to the system browser instead. The
//! views of one environment share a named data store for this installation.
//! Each other environment has its own store. A view is created hidden and the route guard
//! shows it.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, Url, Webview, WebviewBuilder,
    WebviewUrl,
};
use tauri_plugin_opener::OpenerExt;
use ticketry_chat_host::{ChatEndpoint, PairingToken};

use super::view_ending::close_with_page;
use crate::desktop::lifecycle::MAIN_WINDOW_LABEL;

const CHROME_SCRIPT: &str =
    include_str!("../../../../../native/agent-chat/t3-chat-init.t3-0.1.14.js");
const ROUTE_LOCK_SCRIPT: &str =
    include_str!("../../../../../native/agent-chat/t3-chat-route-lock.js");
const READING_POSITION_SCRIPT: &str =
    include_str!("../../../../../native/agent-chat/t3-chat-reading-position.t3-0.1.14.js");

/// The route lock with the environment id spliced in as a JSON string.
pub(crate) fn route_lock_script(environment_id: &str) -> String {
    let literal = serde_json::to_string(environment_id).expect("a string serializes");
    ROUTE_LOCK_SCRIPT.replace("__ENV__", &literal)
}

/// The reading position script with this launch's id: a position lasts as long
/// as the launch, so Ticketry still starts with each chat at its end.
fn reading_position_script() -> String {
    static LAUNCH: OnceLock<uuid::Uuid> = OnceLock::new();
    let launch = LAUNCH.get_or_init(uuid::Uuid::new_v4);
    READING_POSITION_SCRIPT.replace("__LAUNCH__;", &format!("\"{launch}\";"))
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
    data_store: [u8; 16],
) -> Result<Webview<R>, String> {
    let url = thread_url(endpoint.as_ref(), thread_id, None)?;
    let environment_id = endpoint.environment_id().to_owned();
    let navigation = endpoint;
    let opener = app.clone();
    let builder = WebviewBuilder::new(label, WebviewUrl::External(url))
        .initialization_script(CHROME_SCRIPT)
        .initialization_script(route_lock_script(&environment_id))
        .initialization_script(reading_position_script())
        .on_navigation(move |url| {
            url.as_str() == "about:blank" || navigation.is_on_origin(url.as_str())
        })
        .on_new_window(move |url, _features| {
            if matches!(url.scheme(), "http" | "https") {
                let _ = opener.opener().open_url(url.as_str(), None::<&str>);
            }
            NewWindowResponse::Deny
        })
        .data_store_identifier(data_store)
        .focused(false);
    hidden_chat_child(app, builder).await
}

pub(super) async fn hidden_chat_child<R: Runtime>(
    app: &AppHandle<R>,
    builder: WebviewBuilder<R>,
) -> Result<Webview<R>, String> {
    let window = app
        .get_window(MAIN_WINDOW_LABEL)
        .ok_or_else(|| "the main window is not open".to_owned())?;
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
            let _ = close_with_page(&orphan);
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
    fn a_reading_position_belongs_to_one_launch() {
        let script = reading_position_script();
        assert!(!script.contains("var LAUNCH = __LAUNCH__;"));
        assert_eq!(script, reading_position_script());
    }

    #[test]
    fn the_init_scripts_are_the_pinned_files() {
        assert!(CHROME_SCRIPT.contains("t3@0.1.14"));
        assert!(!CHROME_SCRIPT.contains("desktopBridge ="));
        assert!(ROUTE_LOCK_SCRIPT.contains("window.__ticketryRoute"));
    }
}

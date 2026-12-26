//! Named browsing data per installation and chat environment.

use std::{ffi::c_void, path::Path, time::Duration};

use tauri::{AppHandle, Runtime, Url, Webview, WebviewBuilder, WebviewUrl};
use tokio::sync::oneshot;

use super::view_builder::hidden_chat_child;
use super::view_ending::close_with_page;

/// Namespace for Ticketry's named WKWebsiteDataStores (macOS 14 and later).
const CHAT_STORE_NAMESPACE: [u8; 16] = [
    0x7c, 0x3e, 0x51, 0x0a, 0x9d, 0x42, 0x4b, 0x1f, 0x8e, 0x6a, 0x2d, 0x93, 0x05, 0xc1, 0x77, 0xe4,
];

pub(crate) fn chat_store_namespace(data_directory: &Path) -> uuid::Uuid {
    uuid::Uuid::new_v5(
        &uuid::Uuid::from_bytes(CHAT_STORE_NAMESPACE),
        data_directory.as_os_str().as_encoded_bytes(),
    )
}

pub(crate) fn chat_store_identifier(namespace: uuid::Uuid, environment: &str) -> [u8; 16] {
    *uuid::Uuid::new_v5(&namespace, environment.as_bytes()).as_bytes()
}

type ClearCompletion = extern "C" fn(*mut c_void, bool);

extern "C" {
    fn ticketry_chat_clear_data_store(
        view: *mut c_void,
        context: *mut c_void,
        complete: ClearCompletion,
    );
}

extern "C" fn clear_complete(context: *mut c_void, cleared: bool) {
    // The bridge completes once and returns ownership of this sender.
    let sender = unsafe { Box::from_raw(context.cast::<oneshot::Sender<bool>>()) };
    let _ = sender.send(cleared);
}

async fn clear_view_store<R: Runtime>(view: &Webview<R>) -> Result<(), String> {
    let (sender, receiver) = oneshot::channel();
    view.with_webview(move |platform_view| {
        let context = Box::into_raw(Box::new(sender)).cast();
        unsafe { ticketry_chat_clear_data_store(platform_view.inner(), context, clear_complete) };
    })
    .map_err(|error| error.to_string())?;
    let cleared = tokio::time::timeout(Duration::from_secs(5), receiver)
        .await
        .map_err(|_| "The chat device's browsing data cleanup timed out.".to_owned())?
        .map_err(|error| error.to_string())?;
    if cleared {
        Ok(())
    } else {
        Err("The chat device's browsing data store could not be found.".to_owned())
    }
}

/// Forget one disconnected environment after its chat views have closed.
/// Clear the store first because WebKit can still have its cookies in the
/// shared network process even after removing its persistent directory.
pub(crate) async fn clear_chat_store<R: Runtime>(
    app: &AppHandle<R>,
    store: [u8; 16],
) -> Result<(), String> {
    let builder = WebviewBuilder::new(
        "ticketry-chat-store-cleanup",
        WebviewUrl::External(Url::parse("about:blank").expect("valid neutral URL")),
    )
    .on_navigation(|url| url.as_str() == "about:blank")
    .data_store_identifier(store)
    .focused(false);
    let view = hidden_chat_child(app, builder).await?;
    let cleared = clear_view_store(&view).await;
    close_with_page(&view).map_err(|error| error.to_string())?;
    cleared?;

    const RELEASE_WAIT: Duration = Duration::from_millis(50);
    for attempt in 0..3 {
        match app.remove_data_store(store).await {
            Ok(()) => return Ok(()),
            Err(error) if attempt == 2 => return Err(error.to_string()),
            Err(_) => tokio::time::sleep(RELEASE_WAIT).await,
        }
    }
    unreachable!("the final attempt returns")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_are_isolated_by_data_directory_and_environment() {
        let installed = chat_store_namespace(Path::new("/app-data/ticketry"));
        let debug = chat_store_namespace(Path::new("/worktree/debug-data"));
        let first = chat_store_identifier(installed, "first-environment");
        // Moving to a different port never changes the environment's id.
        assert_eq!(first, chat_store_identifier(installed, "first-environment"));
        assert_ne!(
            first,
            chat_store_identifier(installed, "second-environment")
        );
        assert_ne!(first, chat_store_identifier(debug, "first-environment"));
        assert_ne!(first, CHAT_STORE_NAMESPACE);
    }
}

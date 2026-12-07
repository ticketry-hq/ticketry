//! Channel payloads delivered straight to the web view that owns the channel.
//!
//! Tauri parks a large channel payload in one app-wide queue keyed by a
//! sequential id and lets the page collect it with `plugin:__TAURI_CHANNEL__|fetch`,
//! a command the capability checks do not cover. Once a chat web view shares
//! the window, T3's page could collect payloads meant for Ticketry's page. In
//! builds with chat views every payload is therefore evaluated into its
//! owner's page, the way Tauri already sends small ones, and the queue stays
//! empty.

use tauri::ipc::{CallbackFn, InvokeResponseBody};
use tauri::{Runtime, Webview};

/// The script Tauri's own direct path runs for one channel message.
fn delivery_script(callback: CallbackFn, index: usize, body: &InvokeResponseBody) -> String {
    let message = match body {
        InvokeResponseBody::Json(json) => json.clone(),
        InvokeResponseBody::Raw(bytes) => format!(
            "new Uint8Array({}).buffer",
            serde_json::to_string(bytes).unwrap_or_else(|_| "[]".to_owned())
        ),
    };
    format!(
        "window.__TAURI_INTERNALS__.runCallback({}, {{ message: {message}, index: {index} }})",
        callback.0
    )
}

/// Channel interceptor: always consumes the payload, so nothing is queued.
pub(crate) fn deliver_to_owner<R: Runtime>(
    webview: &Webview<R>,
    callback: CallbackFn,
    index: usize,
    body: &InvokeResponseBody,
) -> bool {
    if let Err(error) = webview.eval(delivery_script(callback, index, body)) {
        eprintln!("[agent-chat] channel payload not delivered: {error}");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_and_bytes_use_tauris_message_shape() {
        let json = delivery_script(
            CallbackFn(7),
            2,
            &InvokeResponseBody::Json("{\"a\":1}".into()),
        );
        assert_eq!(
            json,
            "window.__TAURI_INTERNALS__.runCallback(7, { message: {\"a\":1}, index: 2 })"
        );
        let raw = delivery_script(CallbackFn(7), 3, &InvokeResponseBody::Raw(vec![1, 2]));
        assert!(
            raw.contains("message: new Uint8Array([1,2]).buffer, index: 3"),
            "{raw}"
        );
    }

    /// Queues one large payload for the main page's channel, then lets the
    /// chat view try every plausible queue id. Returns how many it collected.
    fn payloads_a_chat_page_collects(intercept: bool) -> usize {
        use crate::desktop::child_webview_harness::{app_with_chat_child, invoke_raw};
        use tauri::http::{HeaderMap, HeaderValue};
        use tauri::ipc::{InvokeBody, JavaScriptChannelId, Response};

        let views = app_with_chat_child(
            |builder| {
                if intercept {
                    builder.channel_interceptor(deliver_to_owner)
                } else {
                    builder
                }
            },
            |_| false,
        );
        let id: JavaScriptChannelId = "__CHANNEL__:5".parse().expect("channel id");
        id.channel_on::<_, Response>(views.main.clone())
            .send(Response::new(vec![7u8; 1 << 20]))
            .expect("payload sent");
        (0..4096)
            .filter(|data_id| {
                let mut headers = HeaderMap::new();
                headers.insert("Tauri-Channel-Id", HeaderValue::from(*data_id));
                invoke_raw(
                    &views.chat,
                    "plugin:__TAURI_CHANNEL__|fetch",
                    InvokeBody::default(),
                    headers,
                )
                .is_ok()
            })
            .count()
    }

    #[test]
    fn a_chat_page_cannot_collect_the_main_pages_channel_payloads() {
        assert_eq!(
            payloads_a_chat_page_collects(false),
            1,
            "without the interceptor Tauri's queue hands the payload to any caller"
        );
        assert_eq!(payloads_a_chat_page_collects(true), 0);
    }
}

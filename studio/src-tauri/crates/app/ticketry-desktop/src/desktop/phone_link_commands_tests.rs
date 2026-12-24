use serde_json::json;

use super::*;
use crate::desktop::child_webview_harness::{app_with_chat_child, invoke};

/// A chat page inside the window could otherwise mint itself a pairing code.
#[test]
fn only_the_main_page_reaches_the_phone_link() {
    let views = app_with_chat_child(
        |builder| builder.manage(DesktopServiceState::new()),
        tauri::generate_handler![
            phone_link_status,
            phone_link_set_enabled,
            phone_link_create_code,
            phone_link_remove_device
        ],
    );
    for (command, arguments) in [
        ("phone_link_status", json!({})),
        ("phone_link_set_enabled", json!({ "enabled": true })),
        ("phone_link_create_code", json!({})),
        ("phone_link_remove_device", json!({ "deviceId": "a-phone" })),
    ] {
        let refused = invoke(&views.chat, command, arguments.clone()).unwrap_err();
        assert!(refused.contains(REFUSAL), "{command}: {refused}");
        // Before the link has started, Settings hears that instead of a crash.
        let early = invoke(&views.main, command, arguments).unwrap_err();
        assert!(early.contains("not ready yet"), "{command}: {early}");
    }
}

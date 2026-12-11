//! The chat commands in both builds: only Ticketry's main page may call them,
//! and a launch without a development endpoint reports chat as absent.

use serde_json::{json, Value};

use super::*;
use crate::desktop::child_webview_harness::{app_with_chat_child, invoke, ChildWebviews};

const REFUSAL: &str = "restricted to Ticketry's main web view";

fn chat_app() -> ChildWebviews {
    app_with_chat_child(
        |builder| builder.manage(AgentChatState::disabled()),
        tauri::generate_handler![
            agent_chat_endpoint,
            agent_chat_select,
            agent_chat_open_remote_in_t3,
            agent_chat_place,
            agent_chat_deselect,
            agent_chat_set_overlay,
            agent_chat_focus,
            agent_chat_close,
            agent_chat_host_restart,
            agent_chat_host_install_status,
            agent_chat_host_install,
            agent_chat_host_install_cancel,
            agent_chat_host_install_from_file,
            agent_chat_host_reinstall,
            agent_chat_server_read,
            agent_chat_server_connect,
            agent_chat_server_set_mode,
            agent_chat_server_check,
            agent_chat_server_disconnect,
        ],
    )
}

const INSTALL_COMMANDS: [&str; 5] = [
    "agent_chat_host_install_status",
    "agent_chat_host_install",
    "agent_chat_host_install_cancel",
    "agent_chat_host_install_from_file",
    "agent_chat_host_reinstall",
];

fn every_command() -> Vec<(&'static str, Value)> {
    let frame = json!({
        "x": 0.0, "y": 40.0, "width": 800.0, "height": 600.0,
        "viewportWidth": 800.0, "viewportHeight": 640.0,
    });
    vec![
        ("agent_chat_endpoint", Value::Null),
        (
            "agent_chat_select",
            json!({ "runId": "run-1", "selection": 1 }),
        ),
        (
            "agent_chat_open_remote_in_t3",
            json!({ "runId": "board:owner:run-1" }),
        ),
        (
            "agent_chat_place",
            json!({ "runId": "run-1", "frame": frame }),
        ),
        (
            "agent_chat_deselect",
            json!({ "runId": "run-1", "selection": 1 }),
        ),
        ("agent_chat_set_overlay", json!({ "open": true })),
        ("agent_chat_focus", json!({ "runId": "run-1" })),
        ("agent_chat_close", json!({ "runId": "run-1" })),
        ("agent_chat_host_restart", Value::Null),
        ("agent_chat_server_read", Value::Null),
        ("agent_chat_server_connect", json!({"link": "untrusted"})),
        ("agent_chat_server_set_mode", json!({"mode": "builtIn"})),
        ("agent_chat_server_check", Value::Null),
        (
            "agent_chat_server_disconnect",
            json!({"environmentId": "untrusted"}),
        ),
    ]
    .into_iter()
    .chain(INSTALL_COMMANDS.map(|command| (command, Value::Null)))
    .collect()
}

#[test]
fn a_chat_view_cannot_call_any_chat_command() {
    let app = chat_app();
    for (command, arguments) in every_command() {
        let refusal = invoke(&app.chat, command, arguments).expect_err(command);
        assert!(refusal.contains(REFUSAL), "{command}: {refusal}");
    }
}

#[test]
fn without_an_endpoint_the_main_page_sees_no_chat() {
    let app = chat_app();
    assert_eq!(
        invoke(&app.main, "agent_chat_endpoint", Value::Null),
        Ok(Value::Null)
    );
    let error = invoke(
        &app.main,
        "agent_chat_select",
        json!({ "runId": "run-1", "selection": 1 }),
    )
    .expect_err("no chat to select");
    assert!(!error.contains(REFUSAL), "{error}");
}

#[test]
fn without_a_supervised_host_retry_is_refused_plainly() {
    let app = chat_app();
    let error =
        invoke(&app.main, "agent_chat_host_restart", Value::Null).expect_err("no host to restart");
    assert!(!error.contains(REFUSAL), "{error}");
}

#[test]
fn the_main_page_may_call_each_install_command() {
    let app = chat_app();
    for command in INSTALL_COMMANDS {
        let answer = invoke(&app.main, command, Value::Null).expect(command);
        assert!(answer.is_object(), "{command}: {answer}");
    }
}

//! The phone commands' caller gate, no-host reasons, readiness refusals and
//! codes. Ready-path cases live in ticketry-chat-host, whose fakes are
//! compiled for its own tests only.

use std::sync::Arc;

use serde_json::{json, Value};
use tauri::Manager;
use ticketry_chat_host::{ChatHostConfig, ChatHostSupervisor};

use super::*;
use crate::desktop::chat_host_runtime::ChatHostAbsence;
use crate::desktop::child_webview_harness::{app_with_chat_child, invoke, ChildWebviews};

fn phone_app() -> ChildWebviews {
    app_with_chat_child(
        |builder| {
            builder
                .manage(DesktopServiceState::new())
                .manage(PhonePairingSlot::default())
        },
        tauri::generate_handler![
            phone_access_read,
            phone_access_save_route,
            phone_pairing_create,
            phone_pairing_check,
            phone_pairing_withdraw,
            phone_device_revoke,
        ],
    )
}

fn every_command() -> Vec<(&'static str, Value)> {
    vec![
        ("phone_access_read", Value::Null),
        (
            "phone_access_save_route",
            json!({"route": {"kind": "address", "origin": "https://h.example"}}),
        ),
        ("phone_pairing_create", Value::Null),
        ("phone_pairing_check", json!({"id": "pair-1"})),
        ("phone_pairing_withdraw", json!({"id": "pair-1"})),
        ("phone_device_revoke", json!({"sessionId": "s-1"})),
    ]
}

/// The error a command answered, as the page receives it.
fn code(result: Result<Value, String>) -> String {
    result.expect_err("an error").trim_matches('"').to_owned()
}

/// A supervisor that can never become Ready: its executable is `/usr/bin/false`.
struct NotReadyHost {
    supervisor: Arc<ChatHostSupervisor>,
    data: tempfile::TempDir,
}

impl NotReadyHost {
    fn attach(app: &ChildWebviews, port: u16) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = ChatHostConfig::new("/usr/bin/false".into(), port, data.path()).unwrap();
        let supervisor =
            tauri::async_runtime::block_on(async { ChatHostSupervisor::start(config) });
        *app.main
            .state::<DesktopServiceState>()
            .chat_host
            .lock()
            .unwrap() = Some(supervisor.clone());
        Self { supervisor, data }
    }

    fn route_file(&self) -> std::path::PathBuf {
        self.data.path().join("chat-host").join("phone-route.json")
    }

    fn write_route(&self, text: &str) {
        std::fs::create_dir_all(self.route_file().parent().unwrap()).unwrap();
        std::fs::write(self.route_file(), text).unwrap();
    }
}

impl Drop for NotReadyHost {
    fn drop(&mut self) {
        let supervisor = self.supervisor.clone();
        tauri::async_runtime::block_on(async move { supervisor.shutdown().await });
    }
}

#[test]
fn phone_commands_refuses_chat_webview() {
    let app = phone_app();
    for (command, arguments) in every_command() {
        let refusal = code(invoke(&app.chat, command, arguments));
        assert!(
            refusal.contains("restricted to Ticketry's main web view"),
            "{command}: {refusal}"
        );
    }
}

#[test]
fn phone_commands_no_supervisor_answers_the_recorded_reason() {
    let app = phone_app();
    for (command, arguments) in every_command() {
        assert_eq!(
            code(invoke(&app.main, command, arguments)),
            "noChatHost.notStarted",
            "{command}"
        );
    }
    for (absence, expected) in [
        (ChatHostAbsence::NeedsMacOS14, "noChatHost.needsMacOS14"),
        (ChatHostAbsence::NotConfigured, "noChatHost.notConfigured"),
        (ChatHostAbsence::ConfigInvalid, "noChatHost.configInvalid"),
        (
            ChatHostAbsence::DataDirNotOwned,
            "noChatHost.dataDirNotOwned",
        ),
        (ChatHostAbsence::Stopping, "noChatHost.stopping"),
    ] {
        *app.main
            .state::<DesktopServiceState>()
            .chat_host_absence
            .lock()
            .unwrap() = Some(absence);
        for (command, arguments) in every_command() {
            assert_eq!(
                code(invoke(&app.main, command, arguments)),
                expected,
                "{command}"
            );
        }
    }
}

/// overhaul-944 (Rust, plan D18): in an attached launch every phone command
/// answers `noChatHost.attached` before it looks for a host, so none lists,
/// mints or revokes anything on the user's own T3 Code, even if a host were
/// installed.
#[test]
fn overhaul_944_an_attached_launch_answers_attached_to_every_phone_command() {
    use crate::desktop::attached_chat_host::LaunchMode;
    let app = phone_app();
    let _ = app
        .main
        .state::<DesktopServiceState>()
        .chat_launch_mode
        .set(LaunchMode::Attached);
    for (command, arguments) in every_command() {
        assert_eq!(
            code(invoke(&app.main, command, arguments)),
            "noChatHost.attached",
            "{command}"
        );
    }
    let host = NotReadyHost::attach(&app, 47335);
    host.write_route(r#"{"kind":"address","origin":"https://h.example"}"#);
    for (command, arguments) in every_command() {
        assert_eq!(
            code(invoke(&app.main, command, arguments)),
            "noChatHost.attached",
            "{command}"
        );
    }
}

#[test]
fn phone_commands_refuses_writes_when_not_ready() {
    let app = phone_app();
    let host = NotReadyHost::attach(&app, 47333);
    host.write_route(r#"{"kind":"address","origin":"https://h.example"}"#);
    for (command, arguments) in [
        ("phone_pairing_create", Value::Null),
        ("phone_pairing_check", json!({"id": "pair-1"})),
        ("phone_device_revoke", json!({"sessionId": "s-1"})),
    ] {
        assert_eq!(
            code(invoke(&app.main, command, arguments)),
            "hostNotReady",
            "{command}"
        );
    }
    assert_eq!(
        invoke(
            &app.main,
            "phone_pairing_withdraw",
            json!({"id": "not-shown"})
        ),
        Ok(Value::Null)
    );
}

#[test]
fn phone_commands_read_and_save_route_work_when_not_ready() {
    let app = phone_app();
    let host = NotReadyHost::attach(&app, 47334);
    host.write_route(r#"{"kind":"address","origin":"https://mac.tail1234.ts.net"}"#);
    let read = invoke(&app.main, "phone_access_read", Value::Null).unwrap();
    assert_ne!(read["host"]["state"], json!("ready"));
    assert_eq!(
        read["route"],
        json!({"kind": "address", "origin": "https://mac.tail1234.ts.net"})
    );
    assert_eq!(read["routeError"], Value::Null);
    assert_eq!(read["addressCheck"], Value::Null);
    assert_eq!(read["devices"], Value::Null);
    assert_eq!(read["sidecarPort"], json!(47334));
    assert_eq!(
        read["tailscale"]["command"],
        json!("tailscale serve --https=443 --bg http://127.0.0.1:47334")
    );
    assert_eq!(read["connectGuide"]["executable"], json!("/usr/bin/false"));
    assert_eq!(read["phoneApp"]["protocol"], json!(2));

    let slot = app.main.state::<PhonePairingSlot>();
    let before = slot.generation();
    let saved = invoke(
        &app.main,
        "phone_access_save_route",
        json!({"route": {"kind": "t3Connect"}}),
    )
    .unwrap();
    assert_eq!(
        saved["route"],
        json!({"kind": "t3Connect", "lastOrigin": "https://mac.tail1234.ts.net"})
    );
    assert_eq!(saved["connect"], Value::Null);
    assert_eq!(
        saved["connectChecking"],
        json!(false),
        "no refresh while not Ready"
    );
    assert_eq!(slot.generation(), before + 1);

    host.write_route("{");
    let unreadable = invoke(&app.main, "phone_access_read", Value::Null).unwrap();
    assert_eq!(unreadable["route"], json!({"kind": "notSet"}));
    assert_eq!(unreadable["routeError"], json!("routeUnreadable"));
}

#[test]
fn phone_commands_codes_only_cross_ipc() {
    let app = phone_app();
    let _host = NotReadyHost::attach(&app, 47333);
    let mut codes = Vec::new();
    for (origin, expected) in [
        ("localhost:47830", "invalidAddress.loopback"),
        ("ftp://x", "invalidAddress.scheme"),
        ("https://x/pair", "invalidAddress.path"),
        ("", "invalidAddress.empty"),
    ] {
        let error = code(invoke(
            &app.main,
            "phone_access_save_route",
            json!({"route": {"kind": "address", "origin": origin}}),
        ));
        assert_eq!(error, expected);
        codes.push(error);
    }
    codes.push(code(invoke(&app.main, "phone_pairing_create", Value::Null)));
    for code in codes {
        assert!(
            code.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'),
            "{code}"
        );
    }
}

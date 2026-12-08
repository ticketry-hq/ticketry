//! The install commands' wire answers and refusals, from the main page and
//! from a chat view.

use serde_json::{json, Value};
use ticketry_chat_host::t3_release_pin;

use super::*;
use crate::desktop::chat_host_install_runtime::tests::NoSupervision;
use crate::desktop::child_webview_harness::{app_with_chat_child, invoke, ChildWebviews};

const ACTIONS: [&str; 4] = [
    "agent_chat_host_install",
    "agent_chat_host_install_cancel",
    "agent_chat_host_install_from_file",
    "agent_chat_host_reinstall",
];

fn app(decided: Option<Result<Arc<ChatHostInstaller>, InstallRefusal>>) -> ChildWebviews {
    app_with_chat_child(
        move |builder| {
            let state = DesktopServiceState::new();
            if let Some(decided) = decided {
                let _ = state.chat_host_installer.set(decided);
            }
            builder.manage(state)
        },
        tauri::generate_handler![
            agent_chat_host_install_status,
            agent_chat_host_install,
            agent_chat_host_install_cancel,
            agent_chat_host_install_from_file,
            agent_chat_host_reinstall,
        ],
    )
}

#[test]
fn answers_are_a_status_or_a_refusal_on_the_wire() {
    let pin = t3_release_pin();
    assert_eq!(
        serde_json::to_value(InstallAnswer::Refused { refused: InstallRefusal::NotOwned }).unwrap(),
        json!({ "refused": "notOwned" })
    );
    let status = ChatHostInstallStatus::NotInstalled { partial_bytes: 0, complete: false };
    assert_eq!(
        serde_json::to_value(InstallAnswer::Status(status)).unwrap(),
        json!({
            "state": "notInstalled", "partialBytes": 0, "complete": false,
            "version": pin.version, "archiveBytes": pin.asset.bytes,
        })
    );
}

#[test]
fn each_refusal_is_answered_as_a_value_with_its_status() {
    for (refusal, state, code) in [
        (InstallRefusal::Unsupported, "unsupported", "unsupported"),
        (InstallRefusal::External, "external", "external"),
        (InstallRefusal::NotOwned, "notOwned", "notOwned"),
        // Plan S5, D-92: an attached launch installs nothing.
        (InstallRefusal::AttachedServer, "attached", "attachedServer"),
    ] {
        let app = app(Some(Err(refusal)));
        let status = invoke(&app.main, "agent_chat_host_install_status", Value::Null).unwrap();
        assert_eq!(status["state"], state);
        for command in ACTIONS {
            let answer = invoke(&app.main, command, Value::Null).expect(command);
            assert_eq!(answer, json!({ "refused": code }), "{command}");
        }
    }
}

#[test]
fn before_startup_decides_the_status_is_checking_and_commands_are_busy() {
    let app = app(None);
    let status = invoke(&app.main, "agent_chat_host_install_status", Value::Null).unwrap();
    assert_eq!(status["state"], "checking");
    for command in ACTIONS {
        let answer = invoke(&app.main, command, Value::Null).expect(command);
        assert_eq!(answer, json!({ "refused": "busy" }), "{command}");
    }
}

#[test]
fn a_chat_view_cannot_call_an_install_command() {
    let app = app(Some(Err(InstallRefusal::NotOwned)));
    for command in ACTIONS.into_iter().chain(["agent_chat_host_install_status"]) {
        let refusal = invoke(&app.chat, command, Value::Null).expect_err(command);
        assert!(refusal.contains(INSTALL_REFUSAL), "{command}: {refusal}");
    }
}

#[tokio::test]
async fn a_cancelled_chooser_leaves_the_status_unchanged() {
    let data = tempfile::tempdir().unwrap();
    let installer = ChatHostInstaller::new(data.path(), "0.0.0-test", Arc::new(NoSupervision));
    let before = installer.status();
    assert_eq!(install_chosen(&installer, None), Ok(InstallAnswer::Status(before.clone())));
    assert_eq!(installer.status(), before);
}

#[test]
fn a_running_install_is_busy_for_a_file_or_reinstall() {
    assert!(running(&ChatHostInstallStatus::Verifying));
    assert!(running(&ChatHostInstallStatus::Downloading { received: 1, total: 2, attempt: 1 }));
    assert!(!running(&ChatHostInstallStatus::Damaged));
    assert!(!running(&ChatHostInstallStatus::Installed { version: "0.1.14".into() }));
}

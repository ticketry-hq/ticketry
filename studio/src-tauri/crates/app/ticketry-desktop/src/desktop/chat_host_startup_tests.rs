//! An install's hold on the running supervisor (D-37): taken once, kept
//! across a failed reinstall, released into one restart; with no supervisor
//! the host is started instead. An installed release marks the chat slot
//! before its launch check, so startup reconciliation waits for the host.

use std::time::Duration;

use super::*;
use ticketry_chat_host::ChatHostConfig;

fn supervisor(data: &tempfile::TempDir) -> Arc<ChatHostSupervisor> {
    let config = ChatHostConfig::new("/usr/bin/false".into(), 47396, data.path()).unwrap();
    ChatHostSupervisor::start(config)
}

#[tokio::test]
async fn before_replace_holds_once_and_after_installed_restarts_once() {
    let data = tempfile::tempdir().unwrap();
    let supervisor = supervisor(&data);
    let hold = HeldSupervisor::default();
    hold.take(Some(&supervisor));
    hold.take(Some(&supervisor));
    assert!(hold.is_held(), "a failed reinstall keeps its hold");
    assert_eq!(hold.release_into(Some(supervisor.clone())), AfterInstall::Restarted);
    assert!(!hold.is_held());
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_failed_file_install_drops_only_the_hold_it_took() {
    let data = tempfile::tempdir().unwrap();
    let supervisor = supervisor(&data);
    let hold = HeldSupervisor::default();
    hold.take(Some(&supervisor));
    assert!(hold.release_after_failure(Some(supervisor.clone())));
    assert!(!hold.is_held(), "the file install's own hold is released");

    hold.take(Some(&supervisor));
    hold.take(Some(&supervisor));
    assert!(!hold.release_after_failure(Some(supervisor.clone())));
    assert!(hold.is_held(), "a failed reinstall's hold stays");
    assert_eq!(hold.release_into(Some(supervisor.clone())), AfterInstall::Restarted);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn with_no_supervisor_nothing_is_held_and_the_host_is_started() {
    let hold = HeldSupervisor::default();
    hold.take(None);
    assert!(!hold.is_held());
    assert_eq!(hold.release_into(None), AfterInstall::StartHost);
}

#[test]
fn an_installed_release_marks_the_slot_before_its_launch_check() {
    let grace = Duration::from_secs(120);
    let installed = || ChatHostExecutable::Installed {
        dir: "/data/chat-host/runtime/versions/0.1.14".into(),
        executable: "/data/chat-host/runtime/versions/0.1.14/t3".into(),
    };
    let slot = ChatHostSlot::new();
    let checked = checked_install(installed(), Some("installer"), &slot);
    assert_eq!(checked.map(|(_, installer)| installer), Some("installer"));
    assert!(slot.is_starting(grace), "recovery sees a host on its way");

    for (source, installer) in [
        (ChatHostExecutable::Override("/opt/t3".into()), Some("installer")),
        (installed(), None),
        (ChatHostExecutable::NotInstalled, Some("installer")),
    ] {
        let slot = ChatHostSlot::new();
        assert!(checked_install(source, installer, &slot).is_none());
        assert!(!slot.is_starting(grace), "started at once, or never");
    }
}

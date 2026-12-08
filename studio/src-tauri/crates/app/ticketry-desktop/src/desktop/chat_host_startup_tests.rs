//! An install's hold on the running supervisor (D-37): taken once, kept
//! across a failed reinstall, released into one restart; with no supervisor
//! the host is started instead.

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
async fn with_no_supervisor_nothing_is_held_and_the_host_is_started() {
    let hold = HeldSupervisor::default();
    hold.take(None);
    assert!(!hold.is_held());
    assert_eq!(hold.release_into(None), AfterInstall::StartHost);
}

//! Desktop notices, the owned-directory guard, status relay and Retry.

use std::sync::Mutex;
use std::time::Duration;

use super::*;

/// An attached launch's mismatch is the user's own T3 Code speaking another
/// protocol: the notice names both numbers and the way back, never a
/// profile's server to stop.
#[test]
fn an_attached_version_mismatch_names_the_protocols_and_the_way_back() {
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "2".into(),
        expected: "1".into(),
    };
    let notice = attached_notice_for(&mismatch).expect("mismatch notice");
    assert_eq!(notice.id, "chat-host-attached-version-mismatch");
    assert!(
        notice.message.contains("protocol 2, needs 1"),
        "{}",
        notice.message
    );
    assert!(notice.message.contains("Settings > Conversations"));
    assert!(!notice.message.contains("profile"));
    for quiet in [
        ChatHostStatus::Ready,
        ChatHostStatus::Unreachable,
        ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired),
        ChatHostStatus::Failed(ChatHostStatusReason::ServerChanged),
    ] {
        assert!(attached_notice_for(&quiet).is_none(), "{quiet:?}");
    }
}

#[test]
fn only_a_version_mismatch_or_managed_policy_raises_a_notice() {
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "0.1.15".into(),
        expected: "0.1.14".into(),
    };
    let notice = notice_for(&mismatch).expect("mismatch notice");
    assert_eq!(notice.id, "chat-host-version-mismatch");
    assert!(notice.message.contains("0.1.15") && notice.message.contains("0.1.14"));
    assert!(notice_for(&ChatHostStatus::Failed(ChatHostStatusReason::ManagedPolicy)).is_some());
    for quiet in [
        ChatHostStatus::Off,
        ChatHostStatus::Starting,
        ChatHostStatus::Ready,
        ChatHostStatus::Unreachable,
        ChatHostStatus::Failed(ChatHostStatusReason::GaveUp),
        ChatHostStatus::Failed(ChatHostStatusReason::HomeInUse),
        ChatHostStatus::Failed(ChatHostStatusReason::SignInRefused),
        ChatHostStatus::Failed(ChatHostStatusReason::SpawnFailed),
        ChatHostStatus::Failed(ChatHostStatusReason::SettingsRefused),
        ChatHostStatus::Failed(ChatHostStatusReason::ExecutableChanged),
    ] {
        assert!(notice_for(&quiet).is_none(), "{quiet:?}");
    }
    assert_eq!(CHAT_HOST_STATUS_EVENT, "chat-host-status");
}

#[test]
fn the_host_needs_the_owned_directory() {
    let owned = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let guard = DataDirectoryGuard::acquire(owned.path()).unwrap();
    assert!(owns_directory(&guard, owned.path()).is_ok());
    assert!(owns_directory(&guard, other.path()).is_err());
    guard.release().unwrap();
}

/// A sidecar that never starts gives up on its own status channel.
#[tokio::test]
async fn a_failing_executable_reports_through_the_relay_only() {
    let data = tempfile::tempdir().unwrap();
    let config = ChatHostConfig::new("/usr/bin/false".into(), 47399, data.path()).unwrap();
    let supervisor = ChatHostSupervisor::start(config);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let relayed = tokio::spawn(relay(supervisor.subscribe_status(), move |status| {
        sink.lock().unwrap().push(status.clone());
    }));
    let gave_up = ChatHostStatus::Failed(ChatHostStatusReason::GaveUp);
    let mut status = supervisor.subscribe_status();
    tokio::time::timeout(Duration::from_secs(30), status.wait_for(|s| *s == gave_up))
        .await
        .expect("gave up")
        .unwrap();
    supervisor.shutdown().await;
    drop(supervisor);
    drop(status);
    tokio::time::timeout(Duration::from_secs(5), relayed)
        .await
        .expect("the relay ends with the supervisor")
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.first(), Some(&ChatHostStatus::Starting));
    assert_eq!(seen.last(), Some(&gave_up));
}

#[test]
fn chat_host_runtime_records_one_absence_per_step() {
    for (step, reason) in [
        (StartStep::NoExecutable, ChatHostAbsence::NotConfigured),
        (StartStep::ConfigError, ChatHostAbsence::ConfigInvalid),
        (StartStep::NoChatView, ChatHostAbsence::NeedsMacOS14),
        (StartStep::NotOwner, ChatHostAbsence::DataDirNotOwned),
        (StartStep::Stopping, ChatHostAbsence::Stopping),
    ] {
        assert_eq!(absence_reason(step, true), reason, "{step:?}");
        assert_eq!(
            absence_reason(step, false),
            ChatHostAbsence::NeedsMacOS14,
            "{step:?}"
        );
    }
    let codes: Vec<&str> = [
        ChatHostAbsence::NeedsMacOS14,
        ChatHostAbsence::NotConfigured,
        ChatHostAbsence::ConfigInvalid,
        ChatHostAbsence::DataDirNotOwned,
        ChatHostAbsence::Stopping,
    ]
    .into_iter()
    .map(ChatHostAbsence::code)
    .collect();
    assert_eq!(
        codes,
        [
            "needsMacOS14",
            "notConfigured",
            "configInvalid",
            "dataDirNotOwned",
            "stopping"
        ]
    );
    let state = DesktopServiceState::new();
    assert_eq!(chat_host_absence(&state), "notStarted");
    *state.chat_host_absence.lock().unwrap() = Some(ChatHostAbsence::DataDirNotOwned);
    assert_eq!(chat_host_absence(&state), "dataDirNotOwned");
}

#[test]
fn retry_without_a_supervisor_is_refused() {
    let state = DesktopServiceState::new();
    assert_eq!(restart_chat_host(&state), Err(NO_CHAT_HOST.to_owned()));
}

/// Retry reaches the running supervisor and clears its give-up.
#[tokio::test]
async fn retry_restarts_the_running_supervisor() {
    let data = tempfile::tempdir().unwrap();
    let config = ChatHostConfig::new("/usr/bin/false".into(), 47398, data.path()).unwrap();
    let supervisor = ChatHostSupervisor::start(config);
    let gave_up = ChatHostStatus::Failed(ChatHostStatusReason::GaveUp);
    let mut status = supervisor.subscribe_status();
    tokio::time::timeout(Duration::from_secs(30), status.wait_for(|s| *s == gave_up))
        .await
        .expect("gave up")
        .unwrap();
    let state = DesktopServiceState::new();
    *state.chat_host.lock().unwrap() = Some(supervisor.clone());
    status.borrow_and_update();
    assert_eq!(restart_chat_host(&state), Ok(()));
    tokio::time::timeout(Duration::from_secs(5), status.wait_for(|s| *s != gave_up))
        .await
        .expect("Retry left the give-up")
        .unwrap();
    supervisor.shutdown().await;
}

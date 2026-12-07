//! The one identity predicate at work, and the sidecars in Ticketry's own
//! home that it did not spawn: stopped only once verified as the configured
//! binary on the configured port.

use super::*;

// Identity: adoption, the wait for a spawned child and health polls share one
// predicate.

#[tokio::test]
async fn a_spawned_child_answering_for_another_environment_is_never_ready() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let mut config = fake.config(server.port());
    config.timing.ready_timeout = Duration::from_millis(400);
    write_home_environment_id(&config, "env-other");
    let supervisor = ChatHostSupervisor::start(config);
    assert!(eventually(LIMIT, || fake.serve_count() >= 2).await);
    assert!(!saw(&supervisor, &ChatHostStatus::Ready));
    assert!(supervisor.endpoint().is_none());
    let calls = fake.invocations();
    assert!(
        !calls.iter().any(|c| c.starts_with("auth session issue")),
        "no session for a foreign server: {calls:?}"
    );
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn a_spawned_child_is_not_ready_on_another_pids_record() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let mut config = fake.config(server.port());
    config.timing.ready_timeout = Duration::from_millis(400);
    // A dead pid, so the first look spawns; read-only, so the child cannot
    // replace it.
    write_runtime_record(&config, u32::MAX - 1, server.port());
    let record = config.runtime_record_path();
    let read_only = |mode| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&record, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    read_only(0o444);
    let supervisor = ChatHostSupervisor::start(config.clone());
    assert!(eventually(LIMIT, || !sidecar_pids(&fake).is_empty()).await);
    // While the child waits, the record names this live, answering process.
    read_only(0o644);
    write_runtime_record(&config, std::process::id(), server.port());
    read_only(0o444);
    let child = sidecar_pids(&fake)[0];
    assert!(
        eventually(LIMIT, || !pid_alive(child)).await,
        "another pid's record is never the spawned child: it timed out and was stopped"
    );
    // Only then is the recorded process adopted, as itself.
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 1);
    shut_down(&supervisor, &fake).await;
    read_only(0o644);
}

#[tokio::test]
async fn a_health_poll_that_finds_another_release_ends_in_a_mismatch() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let first = sidecar_pids(&fake)[0];
    server.set_version("0.1.15");
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "0.1.15".into(),
        expected: "0.1.14".into(),
    };
    reach(&supervisor, mismatch).await;
    assert!(!pid_alive(first), "the owned sidecar was stopped");
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn a_health_poll_that_finds_another_environment_is_unreachable() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let config = fake.config(server.port());
    let supervisor = ChatHostSupervisor::start(config.clone());
    reach(&supervisor, ChatHostStatus::Ready).await;
    let first = sidecar_pids(&fake)[0];
    write_home_environment_id(&config, "env-other");
    assert!(eventually(LIMIT, || saw(&supervisor, &ChatHostStatus::Unreachable)).await);
    assert!(eventually(LIMIT, || !pid_alive(first)).await, "stopped");
    assert!(supervisor.endpoint().is_none());
    shut_down(&supervisor, &fake).await;
}

// Sidecars in Ticketry's own home that it did not spawn.

#[tokio::test]
async fn an_unresponsive_adopted_sidecar_is_verified_stopped_and_replaced() {
    let host = FakeHostProcess::start("0.1.14").await;
    host.vouch();
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    write_runtime_record(&config, host.pid(), host.port());
    let supervisor = ChatHostSupervisor::start(config);
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 0, "adopted");
    host.set_unhealthy();
    assert!(eventually(LIMIT, || !host.alive()).await, "stopped");
    assert!(
        eventually(LIMIT, || fake.serve_count() >= 1).await,
        "replaced"
    );
    assert!(!saw(
        &supervisor,
        &ChatHostStatus::Failed(ChatHostStatusReason::HomeInUse)
    ));
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn an_unresponsive_adopted_sidecar_that_fails_the_check_is_left_alone() {
    let host = FakeHostProcess::start("0.1.14").await;
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    write_runtime_record(&config, host.pid(), host.port());
    let supervisor = ChatHostSupervisor::start(config);
    reach(&supervisor, ChatHostStatus::Ready).await;
    host.set_unhealthy();
    assert!(eventually(LIMIT, || fake.serve_count() >= 1).await);
    assert!(host.alive(), "another binary is never stopped");
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn retry_over_a_mismatch_replaces_our_own_old_sidecar() {
    let host = FakeHostProcess::start("0.1.13").await;
    host.vouch();
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    write_runtime_record(&config, host.pid(), host.port());
    let supervisor = ChatHostSupervisor::start(config);
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "0.1.13".into(),
        expected: "0.1.14".into(),
    };
    reach(&supervisor, mismatch).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(host.alive(), "no automatic stop");
    assert_eq!(fake.serve_count(), 0);
    supervisor.restart();
    assert!(
        eventually(LIMIT, || !host.alive()).await,
        "stopped on Retry"
    );
    assert!(
        eventually(LIMIT, || fake.serve_count() >= 1).await,
        "the pinned release spawned"
    );
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn retry_over_an_unverified_mismatch_stops_nothing() {
    let host = FakeHostProcess::start("0.1.13").await;
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    write_runtime_record(&config, host.pid(), host.port());
    let supervisor = ChatHostSupervisor::start(config);
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "0.1.13".into(),
        expected: "0.1.14".into(),
    };
    reach(&supervisor, mismatch.clone()).await;
    supervisor.restart();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(host.alive());
    assert_eq!(fake.serve_count(), 0);
    assert_eq!(supervisor.status(), mismatch);
    shut_down(&supervisor, &fake).await;
}

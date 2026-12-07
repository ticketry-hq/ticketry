//! No session outlives the watch or the bring-up that issued it; Retry stops
//! what it replaces; the give-up counts every restart.

use super::*;

// Sessions: none outlives the watch or the bring-up that issued it.

#[tokio::test]
async fn a_sidecar_that_dies_has_its_session_revoked() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let session = supervisor.endpoint().unwrap().session_id().to_owned();
    kill(sidecar_pids(&fake)[0]);
    assert!(eventually(LIMIT, || revoked(&fake).contains(&session)).await);
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn an_unresponsive_sidecar_has_its_session_revoked() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let session = supervisor.endpoint().unwrap().session_id().to_owned();
    server.state.unhealthy.store(true, Ordering::SeqCst);
    assert!(eventually(LIMIT, || revoked(&fake).contains(&session)).await);
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn a_bring_up_cancelled_after_sign_in_revokes_its_session() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let folder = tempfile::tempdir().unwrap();
    let slow = slow_t3(&fake, folder.path(), "settings:write", 3.0);
    let supervisor = ChatHostSupervisor::start(config_with_executable(&fake, slow, server.port()));
    assert!(
        eventually(LIMIT, || fake
            .invocations()
            .iter()
            .any(|c| c.contains("--scope orchestration:read")))
        .await
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    shut_down(&supervisor, &fake).await;
    assert_eq!(revoked(&fake), ["sess-1"], "{:?}", fake.invocations());
}

#[tokio::test]
async fn shutdown_abandons_a_slow_revoke_within_two_seconds() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let folder = tempfile::tempdir().unwrap();
    let slow = slow_t3(&fake, folder.path(), "session revoke", 5.5);
    let supervisor = ChatHostSupervisor::start(config_with_executable(&fake, slow, server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let session = supervisor.endpoint().unwrap().session_id().to_owned();
    let started = std::time::Instant::now();
    supervisor.shutdown().await;
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(1900) && waited < Duration::from_secs(3),
        "{waited:?}"
    );
    // Abandoned, not forgotten: the count in the log comes from here.
    assert_eq!(supervisor.ledger.outstanding(), [session]);
    shut_down(&supervisor, &fake).await;
}

// Restarts and give-ups.

#[tokio::test]
async fn retry_stops_the_owned_sidecar_before_spawning_another() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let first = sidecar_pids(&fake)[0];
    supervisor.restart();
    assert!(eventually(LIMIT, || fake.serve_count() == 2).await);
    assert!(
        !pid_alive(first),
        "the old sidecar was stopped, not dropped"
    );
    reach(&supervisor, ChatHostStatus::Ready).await;
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn a_sidecar_that_dies_after_each_ready_still_gives_up() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let mut config = fake.config(server.port());
    // The first health poll comes well after the sidecar is killed.
    config.timing.health_interval = Duration::from_millis(400);
    let supervisor = ChatHostSupervisor::start(config);
    let mut status = supervisor.subscribe_status();
    let gave_up = ChatHostStatus::Failed(ChatHostStatusReason::GaveUp);
    let killer = async {
        loop {
            if *status.borrow_and_update() == ChatHostStatus::Ready {
                for pid in sidecar_pids(&fake) {
                    kill(pid);
                }
            }
            if *status.borrow() == gave_up || status.changed().await.is_err() {
                return;
            }
        }
    };
    assert!(
        tokio::time::timeout(Duration::from_secs(20), killer)
            .await
            .is_ok(),
        "never gave up; history {:?}",
        supervisor.signals.history.lock().unwrap()
    );
    assert_eq!(fake.serve_count(), 6, "the first try and five restarts");
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn exit_78_waits_for_a_lock_holder_still_starting() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("serve-mode", "exit78");
    let config = fake.config(server.port());
    let supervisor = ChatHostSupervisor::start(config.clone());
    assert!(eventually(LIMIT, || fake.serve_count() == 1).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    write_runtime_record(&config, std::process::id(), server.port());
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert!(!saw(
        &supervisor,
        &ChatHostStatus::Failed(ChatHostStatusReason::HomeInUse)
    ));
    assert_eq!(fake.serve_count(), 1);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_failed_settings_patch_never_reaches_ready() {
    let server = FakeServer::start().await;
    server.state.refuse_ws.store(true, Ordering::SeqCst);
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(
        &supervisor,
        ChatHostStatus::Failed(ChatHostStatusReason::SettingsRefused),
    )
    .await;
    assert!(!saw(&supervisor, &ChatHostStatus::Ready));
    assert_eq!(fake.serve_count(), 6);
    assert!(
        sidecar_pids(&fake).into_iter().all(|pid| !pid_alive(pid)),
        "every spawned sidecar was stopped"
    );
    let issued = fake
        .invocations()
        .iter()
        .filter(|c| c.starts_with("auth session issue"))
        .count();
    assert_eq!(revoked(&fake).len(), issued, "every session was revoked");
    server.state.refuse_ws.store(false, Ordering::SeqCst);
    supervisor.restart();
    reach(&supervisor, ChatHostStatus::Ready).await;
    shut_down(&supervisor, &fake).await;
}

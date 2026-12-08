use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::*;
use crate::chat_endpoint::ChatEndpoint;
use crate::sidecar_process::pid_alive;
use crate::sidecar_process::tests::FakeHostProcess;
use crate::test_support::{eventually, write_runtime_record, FakeServer, FakeT3};

const LIMIT: Duration = Duration::from_secs(10);

async fn reach(supervisor: &ChatHostSupervisor, wanted: ChatHostStatus) {
    let mut status = supervisor.subscribe_status();
    let reached = tokio::time::timeout(LIMIT, status.wait_for(|s| *s == wanted)).await;
    assert!(
        reached.is_ok(),
        "never {wanted:?}; history {:?}",
        supervisor.signals.history.lock().unwrap()
    );
}

fn saw(supervisor: &ChatHostSupervisor, wanted: &ChatHostStatus) -> bool {
    supervisor.signals.history.lock().unwrap().contains(wanted)
}

fn sidecar_pids(fake: &FakeT3) -> Vec<u32> {
    fake.read("pids")
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

fn kill(pid: u32) {
    // SAFETY: the pid is one of this test's fake sidecars.
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
}

#[test]
fn backoff_doubles_to_the_cap() {
    let timing = SupervisorTiming::default();
    let delays: Vec<u128> = (1..=6)
        .map(|n| restart_delay(&timing, n).as_millis())
        .collect();
    assert_eq!(delays, [100, 200, 400, 800, 1600, 1600]);
}

#[tokio::test]
async fn a_spawned_sidecar_reaches_ready_with_its_session_and_settings() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 1);
    let endpoint = supervisor.endpoint().expect("endpoint while Ready");
    assert_eq!(endpoint.origin(), server.origin());
    assert_eq!(endpoint.environment_id(), "env-fake");
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0].0, "server.updateSettings");
    let calls = fake.invocations();
    assert!(calls
        .iter()
        .any(|c| c.contains("--scope orchestration:read --scope orchestration:operate")));
    assert!(calls
        .iter()
        .any(|c| c.contains("--scope settings:write --scope providers:manage")));
    assert!(
        calls.iter().any(|c| c.starts_with("auth session revoke")),
        "settings session revoked"
    );
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_live_pinned_sidecar_is_adopted_without_a_spawn() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let config = fake.config(server.port());
    write_runtime_record(&config, std::process::id(), server.port());
    let supervisor = ChatHostSupervisor::start(config);
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 0);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn an_adopted_sidecar_that_dies_is_respawned() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let config = fake.config(server.port());
    let mut adopted = std::process::Command::new("/bin/sleep")
        .arg("600")
        .spawn()
        .unwrap();
    write_runtime_record(&config, adopted.id(), server.port());
    let supervisor = ChatHostSupervisor::start(config);
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 0);
    adopted.kill().unwrap();
    adopted.wait().unwrap();
    assert!(
        eventually(LIMIT, || fake.serve_count() == 1).await,
        "respawned"
    );
    reach(&supervisor, ChatHostStatus::Ready).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn an_owned_sidecar_that_crashes_is_restarted() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    kill(sidecar_pids(&fake)[0]);
    assert!(
        eventually(LIMIT, || fake.serve_count() == 2).await,
        "restarted"
    );
    reach(&supervisor, ChatHostStatus::Ready).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn three_failed_polls_publish_unreachable_then_restart() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let first = sidecar_pids(&fake)[0];
    server.state.unhealthy.store(true, Ordering::SeqCst);
    assert!(eventually(LIMIT, || saw(&supervisor, &ChatHostStatus::Unreachable)).await);
    assert!(
        supervisor.endpoint().is_none(),
        "no endpoint while Unreachable"
    );
    assert!(
        eventually(LIMIT, || fake.serve_count() == 2).await,
        "restarted"
    );
    assert!(!pid_alive(first), "the hung owned sidecar was stopped");
    server.state.unhealthy.store(false, Ordering::SeqCst);
    reach(&supervisor, ChatHostStatus::Ready).await;
    supervisor.shutdown().await;
}

/// Shuts down, then waits until every fake sidecar started so far has
/// recorded its pid, so the fake's drop can stop it.
async fn shut_down(supervisor: &ChatHostSupervisor, fake: &FakeT3) {
    supervisor.shutdown().await;
    // A spawn may be in flight: give its script time to count itself.
    tokio::time::sleep(Duration::from_millis(300)).await;
    eventually(Duration::from_secs(2), || {
        sidecar_pids(fake).len() >= fake.serve_count() as usize
    })
    .await;
}

fn revoked(fake: &FakeT3) -> Vec<String> {
    fake.invocations()
        .into_iter()
        .filter_map(|line| {
            let id = line.strip_prefix("auth session revoke ")?;
            id.split_whitespace().next().map(str::to_owned)
        })
        .collect()
}

/// A `t3` that waits `seconds` before running the fake on any call whose
/// arguments contain `pattern`.
fn slow_t3(fake: &FakeT3, folder: &std::path::Path, pattern: &str, seconds: f32) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = folder.join("slow-t3");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncase \"$*\" in *\"{pattern}\"*) sleep {seconds} ;; esac\nexec \"{}\" \"$@\"\n",
            fake.executable().display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    script
}

fn config_with_executable(fake: &FakeT3, executable: PathBuf, port: u16) -> ChatHostConfig {
    let template = fake.config(port);
    let mut config = ChatHostConfig::new(executable, port, &fake.data_dir()).unwrap();
    config.managed_policy_path = template.managed_policy_path.clone();
    config.timing = template.timing;
    config
}

fn write_home_environment_id(config: &ChatHostConfig, id: &str) {
    let folder = config.t3_home().join("userdata");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("environment-id"), id).unwrap();
}

#[tokio::test]
async fn exit_78_without_an_adoptable_server_is_home_in_use() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("serve-mode", "exit78");
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(
        &supervisor,
        ChatHostStatus::Failed(ChatHostStatusReason::HomeInUse),
    )
    .await;
    assert_eq!(fake.serve_count(), 1, "not retried under backoff");
    supervisor.shutdown().await;
}

#[tokio::test]
async fn exit_78_adopts_the_server_that_won_the_race() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("serve-mode", "race78");
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 1);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn an_early_exit_under_a_managed_policy_is_reported() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("serve-exit", "1");
    std::fs::write(fake.managed_policy(), "plist").unwrap();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(
        &supervisor,
        ChatHostStatus::Failed(ChatHostStatusReason::ManagedPolicy),
    )
    .await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn five_failures_give_up_and_restart_resets() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("serve-exit", "1");
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(
        &supervisor,
        ChatHostStatus::Failed(ChatHostStatusReason::GaveUp),
    )
    .await;
    assert_eq!(fake.serve_count(), 6, "the first try and five restarts");
    fake.clear("serve-exit");
    supervisor.restart();
    reach(&supervisor, ChatHostStatus::Ready).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn the_slow_probe_resumes_after_a_give_up() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("serve-exit", "1");
    let mut config = fake.config(server.port());
    config.timing.give_up_probe = Duration::from_millis(300);
    let supervisor = ChatHostSupervisor::start(config);
    reach(
        &supervisor,
        ChatHostStatus::Failed(ChatHostStatusReason::GaveUp),
    )
    .await;
    fake.clear("serve-exit");
    reach(&supervisor, ChatHostStatus::Ready).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_live_mismatched_server_is_reported_and_nothing_is_spawned() {
    let server = FakeServer::start().await;
    server.set_version("0.1.15");
    let fake = FakeT3::new();
    let config = fake.config(server.port());
    write_runtime_record(&config, std::process::id(), server.port());
    let supervisor = ChatHostSupervisor::start(config);
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "0.1.15".into(),
        expected: "0.1.14".into(),
    };
    reach(&supervisor, mismatch).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fake.serve_count(), 0);
    assert!(supervisor.endpoint().is_none());
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_spawned_mismatched_server_is_stopped_and_reported() {
    let server = FakeServer::start().await;
    server.set_version("0.1.15");
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    let mismatch = ChatHostStatus::VersionMismatch {
        found: "0.1.15".into(),
        expected: "0.1.14".into(),
    };
    reach(&supervisor, mismatch).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fake.serve_count(), 1, "no respawn over a mismatch");
    assert!(!pid_alive(sidecar_pids(&fake)[0]));
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_refused_session_is_sign_in_refused() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    fake.set("issue-exit", "3");
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(
        &supervisor,
        ChatHostStatus::Failed(ChatHostStatusReason::SignInRefused),
    )
    .await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn shutdown_revokes_the_session_and_leaves_the_sidecar_running() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let session = supervisor.endpoint().unwrap().session_id().unwrap().to_owned();
    supervisor.shutdown().await;
    assert!(
        pid_alive(sidecar_pids(&fake)[0]),
        "the sidecar outlives Ticketry"
    );
    assert!(fake
        .invocations()
        .iter()
        .any(|c| c.starts_with(&format!("auth session revoke {session}"))));
    let next = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&next, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 1, "the next start adopts");
    next.shutdown().await;
}

#[path = "supervisor_identity_tests.rs"]
mod identity;
#[path = "supervisor_recovery_tests.rs"]
mod recovery;
#[path = "supervisor_upgrade_tests.rs"]
mod upgrade;

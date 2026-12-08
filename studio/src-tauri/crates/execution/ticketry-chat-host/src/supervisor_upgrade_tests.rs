//! An installed release under supervision (D-37, D-38, D-48): an older
//! installed sidecar is replaced with no notice, a changed `t3` never spawns,
//! an install's hold keeps the loop still, and other versions go after Ready.

use super::*;
use crate::install_layout::RuntimeLayout;
use crate::sidecar_process::test_binaries;
use crate::tree_digest::{hash_file, hex};

/// Copies the fake `t3` to `versions/<version>/t3` of the fake's data
/// directory and configures it as that installed release.
fn installed_config(fake: &FakeT3, version: &str, port: u16) -> (ChatHostConfig, PathBuf) {
    let layout = RuntimeLayout::for_data_dir(&fake.data_dir());
    let executable = layout.version_dir(version).join("t3");
    std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
    std::fs::copy(fake.executable(), &executable).unwrap();
    let sha256 = hex(&hash_file(&executable).unwrap());
    let template = fake.config(port);
    let mut config = ChatHostConfig::installed(executable.clone(), sha256, port, &fake.data_dir()).unwrap();
    config.managed_policy_path = template.managed_policy_path.clone();
    config.timing = template.timing;
    (config, executable)
}

fn append_a_byte(path: &std::path::Path) {
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(path).unwrap().write_all(b"\n").unwrap();
}

#[tokio::test]
async fn an_installed_older_sidecar_is_replaced_with_no_notice_or_retry() {
    let host = FakeHostProcess::start("0.1.13").await;
    test_binaries::set_managed(host.port(), std::env::current_exe().unwrap());
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    write_runtime_record(&config, host.pid(), host.port());
    let supervisor = ChatHostSupervisor::start(config);
    assert!(eventually(LIMIT, || !host.alive()).await, "stopped without a Retry");
    assert!(eventually(LIMIT, || fake.serve_count() >= 1).await, "the pinned release spawned");
    let history = supervisor.signals.history.lock().unwrap().clone();
    assert!(
        !history.iter().any(|s| matches!(s, ChatHostStatus::VersionMismatch { .. })),
        "no mismatch notice: {history:?}"
    );
    shut_down(&supervisor, &fake).await;
}

#[tokio::test]
async fn a_changed_executable_never_spawns_until_reinstalled() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let (config, executable) = installed_config(&fake, "0.1.14", server.port());
    let original = std::fs::read(&executable).unwrap();
    append_a_byte(&executable);
    let supervisor = ChatHostSupervisor::start(config);
    reach(&supervisor, ChatHostStatus::Failed(ChatHostStatusReason::ExecutableChanged)).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.serve_count(), 0, "nothing from the changed tree ran");
    let hold = supervisor.hold();
    std::fs::write(&executable, original).unwrap();
    drop(hold);
    supervisor.restart();
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert_eq!(fake.serve_count(), 1);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_hold_keeps_the_loop_from_respawning_until_released() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
    reach(&supervisor, ChatHostStatus::Ready).await;
    let hold = supervisor.hold();
    let killed = sidecar_pids(&fake)[0];
    kill(killed);
    supervisor.restart();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fake.serve_count(), 1, "no bring-up while held");
    drop(hold);
    supervisor.restart();
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert!(fake.serve_count() >= 2, "respawned");
    // Exactly one sidecar runs: no attempt the Retry cancelled is left behind.
    let alive = || -> Vec<u32> { sidecar_pids(&fake).into_iter().filter(|p| pid_alive(*p)).collect() };
    let one = eventually(Duration::from_secs(3), || alive().len() == 1).await;
    assert!(one && !alive().contains(&killed), "live sidecars {:?}", alive());
    supervisor.shutdown().await;
}

#[tokio::test]
async fn other_installed_versions_are_removed_after_ready() {
    let server = FakeServer::start().await;
    let fake = FakeT3::new();
    let (config, executable) = installed_config(&fake, "0.1.14", server.port());
    let layout = RuntimeLayout::for_data_dir(&fake.data_dir());
    let older = layout.version_dir("0.1.13");
    std::fs::create_dir_all(&older).unwrap();
    std::fs::write(older.join("t3"), "old").unwrap();
    std::fs::write(layout.record_path("0.1.13"), "{}").unwrap();
    std::fs::write(layout.record_path("0.1.14"), "{}").unwrap();
    let supervisor = ChatHostSupervisor::start(config);
    reach(&supervisor, ChatHostStatus::Ready).await;
    assert!(eventually(LIMIT, || !older.exists()).await, "the older folder is removed");
    assert!(!layout.record_path("0.1.13").exists());
    assert!(executable.exists() && layout.record_path("0.1.14").exists(), "the one in use stays");
    supervisor.shutdown().await;
}

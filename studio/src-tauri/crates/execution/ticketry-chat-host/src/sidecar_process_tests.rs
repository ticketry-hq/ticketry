use std::collections::HashMap;
use std::process::Stdio as StdStdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::test_support::{eventually, FakeServer, FakeT3};

/// Names the folder that turns [`fake_host_process`] into a fake T3 server.
const FAKE_HOST_DIR: &str = "TICKETRY_CHAT_HOST_TEST_FAKE_HOST_DIR";
const FAKE_HOST_TEST: &str = "sidecar_process::tests::fake_host_process";

/// A fake T3 server in a process of its own (this test binary, re-run as
/// [`fake_host_process`]), so it has a pid that listens on its port, as a real
/// sidecar does. It answers the descriptor with the version given, and stops
/// answering once marked unhealthy. A thread reaps it, so it never lingers as
/// a zombie.
pub(crate) struct FakeHostProcess {
    dir: tempfile::TempDir,
    pid: u32,
    port: u16,
    exited: Arc<AtomicBool>,
}

impl FakeHostProcess {
    pub(crate) async fn start(version: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("version"), version).unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([FAKE_HOST_TEST, "--exact", "--nocapture", "--test-threads=1"])
            .env(FAKE_HOST_DIR, dir.path())
            .stdin(StdStdio::null())
            .stdout(StdStdio::null())
            .stderr(StdStdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let exited = Arc::new(AtomicBool::new(false));
        let flag = exited.clone();
        std::thread::spawn(move || {
            let _ = child.wait();
            flag.store(true, Ordering::SeqCst);
        });
        let port_file = dir.path().join("port");
        assert!(
            eventually(Duration::from_secs(20), || port_file.exists()).await,
            "the fake host process published its port"
        );
        let port = std::fs::read_to_string(&port_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        Self {
            dir,
            pid,
            port,
            exited,
        }
    }

    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn alive(&self) -> bool {
        !self.exited.load(Ordering::SeqCst)
    }

    /// Lets the identity check accept this process as the configured binary
    /// on its port.
    pub(crate) fn vouch(&self) {
        test_binaries::set(self.port, std::env::current_exe().unwrap());
    }

    pub(crate) fn set_unhealthy(&self) {
        std::fs::write(self.dir.path().join("unhealthy"), "").unwrap();
    }
}

impl Drop for FakeHostProcess {
    fn drop(&mut self) {
        if self.alive() {
            // SAFETY: the pid is this fake's own child, not yet reaped.
            unsafe { libc::kill(self.pid as libc::pid_t, libc::SIGKILL) };
        }
    }
}

/// Does nothing in an ordinary test run. Re-run by [`FakeHostProcess`] with
/// its folder set, it serves a fake T3 until that folder is removed.
#[test]
fn fake_host_process() {
    let Some(dir) = std::env::var_os(FAKE_HOST_DIR).map(PathBuf::from) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async move {
        let server = FakeServer::start().await;
        let version = std::fs::read_to_string(dir.join("version")).unwrap();
        server.set_version(version.trim());
        std::fs::write(dir.join("port.tmp"), server.port().to_string()).unwrap();
        std::fs::rename(dir.join("port.tmp"), dir.join("port")).unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
        while dir.is_dir() && tokio::time::Instant::now() < deadline {
            let unhealthy = dir.join("unhealthy").exists();
            server.state.unhealthy.store(unhealthy, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
}

fn recorded_env(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

#[tokio::test]
async fn only_allowlisted_variables_reach_t3() {
    let fake = FakeT3::new();
    let config = fake.config(1);
    let parent = [
        ("PATH", "/usr/bin:/bin"),
        ("HOME", "/Users/someone"),
        ("TICKETRY_DATA_DIR", "/secret/data"),
        ("MUXED_AGENT_RUN_ID", "run-1"),
        ("TICKETRY_MCP_AUTHORIZATION", "credential"),
        ("VITE_DEV_SERVER_URL", "http://127.0.0.1:5174"),
        ("T3CODE_HOME", "/Users/someone/.t3"),
    ]
    .map(|(name, value)| (OsString::from(name), OsString::from(value)));
    let status = t3_command_with_parent(&config, &["env-dump"], parent)
        .status()
        .await
        .unwrap();
    assert!(status.success());
    let env = recorded_env(&fake.read("env-dump.env"));
    assert_eq!(env.get("PATH").map(String::as_str), Some("/usr/bin:/bin"));
    assert_eq!(env.get("HOME").map(String::as_str), Some("/Users/someone"));
    assert_eq!(
        env.get("T3CODE_HOME").map(String::as_str),
        Some(config.t3_home().to_str().unwrap())
    );
    assert_eq!(
        env.get("T3CODE_TELEMETRY_ENABLED").map(String::as_str),
        Some("false")
    );
    for absent in [
        "TICKETRY_DATA_DIR",
        "MUXED_AGENT_RUN_ID",
        "TICKETRY_MCP_AUTHORIZATION",
        "VITE_DEV_SERVER_URL",
    ] {
        assert!(!env.contains_key(absent), "{absent} leaked");
    }
    let args = fake.read("env-dump.args");
    assert!(
        args.contains(&format!("--base-dir {}", config.t3_home().display())),
        "{args}"
    );
}

#[tokio::test]
async fn serve_gets_its_port_home_and_a_built_environment() {
    let fake = FakeT3::new();
    fake.set("serve-exit", "0");
    let config = fake.config(47999);
    let mut child = spawn_serve(&config).unwrap();
    assert!(child.stdout.is_none() && child.stderr.is_none());
    child.wait().await.unwrap();
    let args = fake.read("serve.args");
    assert!(
        args.starts_with("serve --port 47999 --host 127.0.0.1 --base-dir "),
        "{args}"
    );
    let env = recorded_env(&fake.read("serve.env"));
    assert!(
        env.keys().all(|name| !name.starts_with("TICKETRY_")
            && !name.starts_with("MUXED_")
            && name != "VITE_DEV_SERVER_URL"),
        "{:?}",
        env.keys().collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn stderr_goes_to_the_file_and_stdout_nowhere() {
    let fake = FakeT3::new();
    fake.set("serve-exit", "0");
    let config = fake.config(1);
    spawn_serve(&config).unwrap().wait().await.unwrap();
    let log = std::fs::read_to_string(config.stderr_log()).unwrap();
    assert!(log.contains("to-stderr"), "{log}");
    assert!(!log.contains("to-stdout"), "{log}");
}

#[test]
fn a_full_log_rotates_to_dot_one() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("sidecar.stderr.log");
    std::fs::write(&log, "0123456789").unwrap();
    rotate_stderr_log(&log, 100).unwrap();
    assert!(log.exists(), "under the cap it stays");
    rotate_stderr_log(&log, 10).unwrap();
    assert!(!log.exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("sidecar.stderr.log.1")).unwrap(),
        "0123456789"
    );
    rotate_stderr_log(&log, 10).unwrap();
}

#[tokio::test]
async fn the_sidecar_leads_its_own_group_and_outlives_its_handle() {
    let fake = FakeT3::new();
    let config = fake.config(1);
    let child = spawn_serve(&config).unwrap();
    let pid = child.id().unwrap();
    drop(child);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        pid_alive(pid),
        "dropping the handle must not kill the sidecar"
    );
    // SAFETY: getpgid only reads the process group of `pid`.
    let group = unsafe { libc::getpgid(pid as libc::pid_t) };
    assert_eq!(group, pid as libc::pid_t, "own process group");
    signal_group(pid, libc::SIGKILL);
}

#[tokio::test]
async fn stopping_an_owned_sidecar_signals_its_group() {
    let fake = FakeT3::new();
    let config = fake.config(1);
    let mut child = spawn_serve(&config).unwrap();
    let pid = child.id().unwrap();
    stop_owned(&mut child).await;
    assert!(!pid_alive(pid));
}

#[test]
fn liveness_of_absent_and_present_pids() {
    assert!(pid_alive(std::process::id()));
    assert!(!pid_alive(0));
    assert!(!pid_alive(u32::MAX));
}

#[test]
fn another_users_process_is_not_alive() {
    // launchd belongs to root: signal 0 answers EPERM.
    assert!(!pid_alive(1));
}

#[tokio::test]
async fn a_verified_sidecar_is_stopped() {
    let host = FakeHostProcess::start("0.1.14").await;
    host.vouch();
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    assert!(listens_on(host.pid(), host.port()).await);
    assert!(stop_recorded(&config, host.pid()).await);
    assert!(eventually(Duration::from_secs(5), || !host.alive()).await);
}

#[tokio::test]
async fn a_process_running_another_binary_is_never_stopped() {
    let host = FakeHostProcess::start("0.1.14").await;
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    assert_eq!(is_our_sidecar(&config, host.pid()).await, SidecarIdentity::NotOurs);
    assert!(!stop_recorded(&config, host.pid()).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(host.alive());
}

#[tokio::test]
async fn a_process_not_listening_on_the_port_is_never_stopped() {
    let host = FakeHostProcess::start("0.1.14").await;
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other_port = other.local_addr().unwrap().port();
    test_binaries::set(other_port, std::env::current_exe().unwrap());
    let fake = FakeT3::new();
    let config = fake.config(other_port);
    assert!(!stop_recorded(&config, host.pid()).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(host.alive());
}

#[test]
fn an_installed_older_version_is_ours_and_a_foreign_path_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let layout = crate::install_layout::RuntimeLayout::for_data_dir(dir.path());
    let older = layout.version_dir("0.1.13").join("t3");
    let current = layout.version_dir("0.1.14").join("t3");
    let foreign = dir.path().join("elsewhere/t3");
    for path in [&older, &current, &foreign] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "t3").unwrap();
    }
    let managed = crate::install_layout::managed_executables(&layout, "t3");
    let canonical = |p: &std::path::Path| p.canonicalize().unwrap();
    assert_eq!(classify_executable(&canonical(&current), &current, &managed), SidecarIdentity::Configured);
    assert_eq!(classify_executable(&canonical(&older), &current, &managed), SidecarIdentity::ManagedOlder);
    assert_eq!(classify_executable(&canonical(&foreign), &current, &managed), SidecarIdentity::NotOurs);
}

#[tokio::test]
async fn stop_recorded_chat_host_stops_only_a_matching_executable() {
    let host = FakeHostProcess::start("0.1.13").await;
    let fake = FakeT3::new();
    let config = fake.config(host.port());
    crate::test_support::write_runtime_record(&config, host.pid(), host.port());
    let other = fake.data_dir().join("other-t3");
    std::fs::write(&other, "t3").unwrap();
    assert!(!stop_recorded_on_port(&fake.data_dir(), &other, host.port()).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(host.alive());
    let running = std::env::current_exe().unwrap();
    assert!(stop_recorded_on_port(&fake.data_dir(), &running, host.port()).await);
    assert!(eventually(Duration::from_secs(5), || !host.alive()).await);
}

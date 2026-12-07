use std::collections::HashMap;
use std::time::Duration;

use super::*;
use crate::test_support::FakeT3;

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

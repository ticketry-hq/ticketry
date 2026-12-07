//! Opt-in checks against the real pinned `t3@0.1.14`. CI never runs them.
//!
//! ```text
//! TICKETRY_T3_LIVE_EXECUTABLE=<guarded wrapper> \
//! TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> TICKETRY_T3_LIVE_PORT=<port> \
//!   cargo test -p ticketry-chat-host --test live_sidecar -- --ignored --nocapture
//! ```
//!
//! The wrapper must refuse any T3 home outside the scratch data directory. The
//! test leaves the sidecar running (it outlives Ticketry by design); stop it by
//! hand afterwards.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use ticketry_chat_host::{
    mint_pairing_token, ChatEndpoint, ChatHostConfig, ChatHostStatus, ChatHostSupervisor,
    ThreadStanding,
};

fn live_config() -> Option<ChatHostConfig> {
    let executable = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_EXECUTABLE")?);
    let data_dir = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_DATA_DIR")?);
    let port = std::env::var("TICKETRY_T3_LIVE_PORT").ok()?.parse().ok()?;
    assert!(
        !data_dir.to_string_lossy().contains("/.t3"),
        "never point the live test at a real T3 home"
    );
    Some(ChatHostConfig::new(executable, port, &data_dir).unwrap())
}

fn recorded_pid(config: &ChatHostConfig) -> u64 {
    let path = config
        .t3_home()
        .join("userdata")
        .join("server-runtime.json");
    let record: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    record["pid"].as_u64().unwrap()
}

async fn ready(supervisor: &ChatHostSupervisor) {
    let mut status = supervisor.subscribe_status();
    let reached = tokio::time::timeout(
        Duration::from_secs(90),
        status.wait_for(|s| *s == ChatHostStatus::Ready),
    )
    .await;
    assert!(reached.is_ok(), "not Ready: {:?}", supervisor.status());
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary; set TICKETRY_T3_LIVE_*"]
async fn pinned_t3_spawns_is_adopted_and_refuses_a_second_server() {
    let Some(config) = live_config() else {
        eprintln!("TICKETRY_T3_LIVE_* not set; skipped");
        return;
    };

    let first = ChatHostSupervisor::start(config.clone());
    ready(&first).await;
    let pid = recorded_pid(&config);
    let endpoint = first.endpoint().unwrap();
    mint_pairing_token(endpoint.as_ref())
        .await
        .expect("pairing token");
    assert_eq!(
        endpoint
            .thread_standing("ticketry-live-no-such-thread")
            .await,
        ThreadStanding::Missing,
        "the issued bearer reads threads"
    );
    first.shutdown().await;
    eprintln!("spawned and Ready; shut down with the sidecar left running");

    let second = ChatHostSupervisor::start(config.clone());
    ready(&second).await;
    assert_eq!(recorded_pid(&config), pid, "the second start adopted");
    second.shutdown().await;
    eprintln!("adopted the same sidecar");

    let home = config.t3_home();
    let mut duplicate =
        tokio::process::Command::new(std::env::var_os("TICKETRY_T3_LIVE_EXECUTABLE").unwrap())
            .args([
                "serve",
                "--port",
                &config.port().to_string(),
                "--host",
                "127.0.0.1",
                "--base-dir",
            ])
            .arg(&home)
            .env("T3CODE_HOME", &home)
            .env("T3CODE_TELEMETRY_ENABLED", "false")
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
    let status = tokio::time::timeout(Duration::from_secs(60), duplicate.wait())
        .await
        .expect("a second server on the same home exits")
        .unwrap();
    assert_eq!(status.code(), Some(78), "home lock exit");
    eprintln!("a second server on the same home exited 78");
}

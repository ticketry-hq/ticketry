//! The live gate's sidecar outage and readiness waits. Only the process
//! listening on the gate's own port is ever stopped, and only once its
//! command line is confirmed to be the scratch `t3` binary.

use std::process::Command;
use std::time::Duration;

use ticketry_chat_host::{ChatHostStatus, ChatHostSupervisor};

use super::harness::{LiveSettings, PORTS};

/// Kills the verified listener on the gate's port; answers its pid.
pub fn kill_scratch_sidecar(settings: &LiveSettings) -> Result<u32, String> {
    let port = settings.port;
    assert!(PORTS.contains(&port), "only the gate's own ports");
    let listing = Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-t"])
        .output()
        .map_err(|error| error.to_string())?;
    let pids: Vec<u32> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect();
    let [pid] = pids.as_slice() else {
        return Err(format!(
            "expected one listener on {port}, found {}",
            pids.len()
        ));
    };
    let command = Command::new("ps")
        .args(["-o", "command=", "-p", &pid.to_string()])
        .output()
        .map_err(|error| error.to_string())?;
    if !String::from_utf8_lossy(&command.stdout).contains(&settings.binary) {
        return Err("the listener is not the scratch t3 binary".to_owned());
    }
    let killed = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .map_err(|error| error.to_string())?;
    killed
        .success()
        .then_some(*pid)
        .ok_or(format!("kill failed for {pid}"))
}

pub async fn wait_ready(supervisor: &ChatHostSupervisor) {
    wait_status(supervisor, |status| *status == ChatHostStatus::Ready)
        .await
        .expect("the chat host is Ready within two minutes");
}

/// Waits until the status matches; `None` after two minutes.
pub async fn wait_status(
    supervisor: &ChatHostSupervisor,
    matches: impl Fn(&ChatHostStatus) -> bool,
) -> Option<()> {
    let mut status = supervisor.subscribe_status();
    let waited = tokio::time::timeout(Duration::from_secs(120), async {
        status.wait_for(matches).await.is_ok()
    })
    .await;
    waited.ok()?.then_some(())
}

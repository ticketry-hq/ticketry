//! F2's sidecar kill: only the process listening on the gate's own port, and
//! only once its command line is confirmed to be the scratch `t3` binary
//! named by `TICKETRY_G1_T3_BINARY`. Nothing else is ever stopped.

use std::process::Command;

/// Kills the verified listener on `port`; answers what it found.
pub fn kill_scratch_sidecar(port: u16) -> Result<u32, String> {
    assert!((47337..=47338).contains(&port), "only the gate's own ports");
    let binary = std::env::var("TICKETRY_G1_T3_BINARY")
        .map_err(|_| "TICKETRY_G1_T3_BINARY is not set".to_owned())?;
    if !binary.contains("/scratchpad/") {
        return Err("the scratch binary must live in the scratchpad".to_owned());
    }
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
    let command = String::from_utf8_lossy(&command.stdout).to_string();
    if !command.contains(&binary) {
        return Err("the listener is not the scratch t3 binary".to_owned());
    }
    // A pid read from the gate's own port, verified as the scratch t3.
    let killed = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .map_err(|error| error.to_string())?;
    if !killed.success() {
        return Err(format!("kill failed for {pid}"));
    }
    Ok(*pid)
}

//! Spawning and stopping the `t3` sidecar, and the command builder every `t3`
//! CLI call goes through.
//!
//! The environment is built, not inherited: `env_clear()` then an allowlist,
//! so no `TICKETRY_*`, `MUXED_*` or run credential reaches T3 or the agents T3
//! spawns, and a new secret variable is excluded by default. `T3CODE_HOME`
//! and `--base-dir` both name the profile's T3 home, and the working directory
//! is that home, so a call from inside a git worktree never resolves
//! `<worktree>/.t3`.
//!
//! `serve` runs in its own process group with `kill_on_drop(false)`, so it
//! outlives Ticketry and is adopted on the next start. Its stdout (which
//! carries an admin pairing URL) goes to null; its stderr is appended to a
//! capped file that only a person reads. Stderr is never piped to Ticketry: a
//! pipe closed by Ticketry quitting would SIGPIPE the sidecar.

use std::ffi::OsString;
use std::fmt;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};

use crate::host_config::ChatHostConfig;

/// The only parent variables a `t3` process receives.
pub(crate) const ENV_ALLOWLIST: &[&str] = &[
    "PATH", "HOME", "USER", "LOGNAME", "SHELL", "LANG", "LC_ALL", "TMPDIR", "TERM",
];
/// The stderr file is rotated to `.1` before a spawn once it reaches this size.
pub(crate) const STDERR_LOG_CAP: u64 = 5 * 1024 * 1024;
const STOP_GRACE: Duration = Duration::from_secs(5);

/// Why the sidecar could not be started. Never carries output.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SpawnError {
    Prepare(io::ErrorKind),
    Start(io::ErrorKind),
}

impl fmt::Display for SpawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prepare(kind) => write!(f, "could not prepare the chat host folder: {kind}"),
            Self::Start(kind) => write!(f, "could not start the chat host: {kind}"),
        }
    }
}

/// The allowlisted subset of `parent`.
pub(crate) fn allowlisted_environment(
    parent: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    parent
        .into_iter()
        .filter(|(name, _)| {
            name.to_str()
                .is_some_and(|name| ENV_ALLOWLIST.contains(&name))
        })
        .collect()
}

/// `t3 <args> --base-dir <home>` with a built environment.
pub(crate) fn t3_command(config: &ChatHostConfig, args: &[&str]) -> Command {
    t3_command_with_parent(config, args, std::env::vars_os())
}

pub(crate) fn t3_command_with_parent(
    config: &ChatHostConfig,
    args: &[&str],
    parent: impl IntoIterator<Item = (OsString, OsString)>,
) -> Command {
    let home = config.t3_home();
    let mut command = Command::new(config.executable());
    command
        .args(args)
        .arg("--base-dir")
        .arg(&home)
        .env_clear()
        .envs(allowlisted_environment(parent))
        .env("T3CODE_HOME", &home)
        .env("T3CODE_TELEMETRY_ENABLED", "false")
        .stdin(Stdio::null());
    if home.is_dir() {
        command.current_dir(&home);
    }
    command
}

/// Creates the chat-host folders (mode 0700).
pub(crate) fn prepare_folders(config: &ChatHostConfig) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(config.t3_home())?;
    if let Some(logs) = config.stderr_log().parent() {
        builder.create(logs)?;
    }
    Ok(())
}

/// Moves the log to `<log>.1` once it has reached `cap` bytes.
pub(crate) fn rotate_stderr_log(log: &Path, cap: u64) -> io::Result<()> {
    match std::fs::metadata(log) {
        Ok(meta) if meta.len() >= cap => {
            let mut rotated = log.as_os_str().to_owned();
            rotated.push(".1");
            std::fs::rename(log, rotated)
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn open_stderr_log(log: &Path) -> io::Result<File> {
    rotate_stderr_log(log, STDERR_LOG_CAP)?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(log)
}

/// Starts `t3 serve` on the configured loopback port.
pub(crate) fn spawn_serve(config: &ChatHostConfig) -> Result<Child, SpawnError> {
    prepare_folders(config).map_err(|error| SpawnError::Prepare(error.kind()))?;
    let stderr =
        open_stderr_log(&config.stderr_log()).map_err(|error| SpawnError::Prepare(error.kind()))?;
    let port = config.port().to_string();
    let mut command = t3_command(config, &["serve", "--port", &port, "--host", "127.0.0.1"]);
    command
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr))
        .kill_on_drop(false)
        .process_group(0);
    command
        .spawn()
        .map_err(|error| SpawnError::Start(error.kind()))
}

/// True while `pid` names a process, including one owned by another user.
pub(crate) fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 performs only the existence and permission check.
    let answer = unsafe { libc::kill(pid, 0) };
    answer == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn signal_group(pid: u32, signal: libc::c_int) {
    if let Ok(pid) = libc::pid_t::try_from(pid) {
        if pid > 0 {
            // SAFETY: a negative pid addresses the process group led by `pid`.
            unsafe { libc::kill(-pid, signal) };
        }
    }
}

/// Stops a sidecar Ticketry started: SIGTERM to its group, SIGKILL after 5 s.
/// `child` is reaped when given; an adopted sidecar is never passed here.
pub(crate) async fn stop_owned(child: &mut Child) {
    let Some(pid) = child.id() else {
        return;
    };
    signal_group(pid, libc::SIGTERM);
    if tokio::time::timeout(STOP_GRACE, child.wait())
        .await
        .is_err()
    {
        signal_group(pid, libc::SIGKILL);
        let _ = child.wait().await;
    }
}

#[cfg(test)]
#[path = "sidecar_process_tests.rs"]
mod tests;

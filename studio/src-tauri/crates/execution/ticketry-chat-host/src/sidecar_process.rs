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
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};

use crate::host_config::{port_from_environment, ChatHostConfig};
use crate::install_layout::{managed_executables, RuntimeLayout};
use crate::runtime_record::read_runtime_record;

/// The installed executable's name inside a version folder.
const MANAGED_EXECUTABLE: &str = "t3";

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

/// True while `pid` names a process this user may signal. A pid held by
/// another user's process (EPERM) is not a sidecar of ours, so it is not alive.
pub(crate) fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 performs only the existence and permission check.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// The executable `pid` is running, as the kernel reports it.
#[cfg(target_os = "macos")]
pub(crate) fn executable_of(pid: u32) -> Option<PathBuf> {
    let pid = libc::c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is writable for the length passed.
    let length =
        unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    buffer.truncate(length);
    Some(PathBuf::from(std::ffi::OsString::from_vec(buffer)))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn executable_of(_pid: u32) -> Option<PathBuf> {
    None
}

/// True when `pid` holds a TCP listener on 127.0.0.1:`port`.
pub(crate) async fn listens_on(pid: u32, port: u16) -> bool {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-t", "-sTCP:LISTEN"])
        .arg(format!("-p{pid}"))
        .arg(format!("-iTCP@127.0.0.1:{port}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let Ok(Ok(output)) = tokio::time::timeout(STOP_GRACE, output).await else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.trim() == pid.to_string())
}

/// Whose a recorded sidecar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidecarIdentity {
    /// The configured executable.
    Configured,
    /// A `t3` Ticketry installed in this data directory's `versions/` (D-48).
    ManagedOlder,
    NotOurs,
}

/// The sidecar recorded in Ticketry's own T3 home is Ticketry's to stop only
/// when it listens on the configured port and runs the configured binary or
/// one of this data directory's installed versions.
pub(crate) async fn is_our_sidecar(config: &ChatHostConfig, pid: u32) -> SidecarIdentity {
    if !pid_alive(pid) {
        return SidecarIdentity::NotOurs;
    }
    let Some(running) = executable_of(pid).and_then(|path| path.canonicalize().ok()) else {
        return SidecarIdentity::NotOurs;
    };
    let identity = classify_executable(&running, &expected_binary(config), &managed_binaries(config));
    if identity != SidecarIdentity::NotOurs && listens_on(pid, config.port()).await {
        identity
    } else {
        SidecarIdentity::NotOurs
    }
}

/// `running` (canonical) against the configured and the installed binaries.
pub(crate) fn classify_executable(running: &Path, configured: &Path, managed: &[PathBuf]) -> SidecarIdentity {
    if configured.canonicalize().is_ok_and(|configured| configured == running) {
        SidecarIdentity::Configured
    } else if managed.iter().any(|path| path == running) {
        SidecarIdentity::ManagedOlder
    } else {
        SidecarIdentity::NotOurs
    }
}

/// Every installed `versions/*/t3` of the configuration's data directory.
fn managed_binaries(config: &ChatHostConfig) -> Vec<PathBuf> {
    let layout = RuntimeLayout::new(config.chat_host_folder());
    #[allow(unused_mut)]
    let mut managed = managed_executables(&layout, MANAGED_EXECUTABLE);
    #[cfg(test)]
    managed.extend(test_binaries::lookup_managed(config.port()));
    managed
}

/// The binary a sidecar on this configuration runs: the configured executable.
#[cfg(not(test))]
fn expected_binary(config: &ChatHostConfig) -> PathBuf {
    config.executable().to_path_buf()
}

/// Tests run a shell-script `t3`, so a test names the binary its listener
/// process really runs, per port.
#[cfg(test)]
fn expected_binary(config: &ChatHostConfig) -> PathBuf {
    test_binaries::lookup(config.port()).unwrap_or_else(|| config.executable().to_path_buf())
}

#[cfg(test)]
pub(crate) mod test_binaries {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;

    static BY_PORT: Mutex<Option<HashMap<u16, PathBuf>>> = Mutex::new(None);

    pub(crate) fn set(port: u16, binary: PathBuf) {
        BY_PORT
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(port, binary);
    }

    pub(crate) fn lookup(port: u16) -> Option<PathBuf> {
        BY_PORT.lock().unwrap().as_ref()?.get(&port).cloned()
    }

    static MANAGED_BY_PORT: Mutex<Option<HashMap<u16, PathBuf>>> = Mutex::new(None);

    /// Makes the listener on `port` count as an installed older version.
    pub(crate) fn set_managed(port: u16, binary: PathBuf) {
        MANAGED_BY_PORT
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(port, binary);
    }

    pub(crate) fn lookup_managed(port: u16) -> Option<PathBuf> {
        MANAGED_BY_PORT.lock().unwrap().as_ref()?.get(&port).cloned()
    }
}

/// Stops a sidecar this supervisor did not spawn, after [`is_our_sidecar`]
/// confirms it as the configured binary or an installed version: SIGTERM (and SIGCONT, in case it is stopped) to its group
/// when it leads one, else to the pid; SIGKILL after 5 s. False, and nothing
/// signalled, when the check fails.
pub(crate) async fn stop_recorded(config: &ChatHostConfig, pid: u32) -> bool {
    if is_our_sidecar(config, pid).await == SidecarIdentity::NotOurs {
        return false;
    }
    let Ok(raw) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: getpgid only reads the process group of `raw`.
    let target = if unsafe { libc::getpgid(raw) } == raw {
        -raw
    } else {
        raw
    };
    let signal = |signal| {
        // SAFETY: `target` is the checked sidecar or the group it leads.
        unsafe { libc::kill(target, signal) };
    };
    signal(libc::SIGTERM);
    signal(libc::SIGCONT);
    let deadline = tokio::time::Instant::now() + STOP_GRACE;
    while pid_alive(pid) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if pid_alive(pid) {
        signal(libc::SIGKILL);
    }
    true
}

/// Stops the sidecar recorded in `data_dir`'s T3 home when it runs
/// `executable` (or an installed version) on the configured port. For the
/// desktop: before an install replaces a version folder, and on a damaged
/// launch check. False when nothing was verified and stopped.
pub async fn stop_recorded_chat_host(data_dir: &Path, executable: &Path) -> bool {
    match port_from_environment() {
        Ok(port) => stop_recorded_on_port(data_dir, executable, port).await,
        Err(_) => false,
    }
}

pub(crate) async fn stop_recorded_on_port(data_dir: &Path, executable: &Path, port: u16) -> bool {
    let Ok(config) = ChatHostConfig::new(executable.to_path_buf(), port, data_dir) else {
        return false;
    };
    let Some(record) = read_runtime_record(&config.runtime_record_path()) else {
        return false;
    };
    stop_recorded(&config, record.pid).await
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
pub(crate) mod tests;

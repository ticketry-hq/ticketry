//! The settings that place the chat host and say which `t3` it runs.
//!
//! `TICKETRY_T3_EXECUTABLE` overrides the installed pinned `t3` (see
//! `ChatHostExecutable::resolve` for the order); an installed `t3` is
//! re-hashed before every spawn. `TICKETRY_T3_PORT` overrides the
//! fixed default port. The port must stay stable across restarts because T3's
//! session cookie name contains it. A development and a packaged profile on one
//! machine would share the default, so adoption matches the runtime record in
//! this profile's own T3 home, never the port alone.
//!
//! All T3 state lives under `<data-dir>/chat-host/`: the T3 home in `t3-home`
//! and the sidecar's stderr in `logs/sidecar.stderr.log`, and the installed
//! release under `runtime/`.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Environment variable naming the `t3` executable.
pub const T3_EXECUTABLE_VARIABLE: &str = "TICKETRY_T3_EXECUTABLE";
/// Environment variable overriding the sidecar port.
pub const T3_PORT_VARIABLE: &str = "TICKETRY_T3_PORT";
/// The sidecar port when none is set. Proposed value: clear of T3's own default
/// 3773 and of the Phase 0 scratch sidecar's 47313.
pub const T3_DEFAULT_PORT: u16 = 47830;

/// `<data-dir>/chat-host`: every chat host file of this data directory.
pub(crate) fn chat_host_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("chat-host")
}

fn t3_home_in(chat_host_dir: &Path) -> PathBuf {
    chat_host_dir.join("t3-home")
}

const MANAGED_POLICY_PATH: &str = "/Library/Managed Preferences/com.t3tools.t3code.plist";

/// How often and how patiently the supervisor works. Defaults are the LLD's;
/// tests scale them down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SupervisorTiming {
    pub(crate) health_interval: Duration,
    pub(crate) failed_polls_before_restart: u32,
    pub(crate) restart_base_delay: Duration,
    pub(crate) restart_max_delay: Duration,
    pub(crate) max_restart_attempts: u32,
    pub(crate) give_up_probe: Duration,
    pub(crate) ready_timeout: Duration,
    pub(crate) descriptor_timeout: Duration,
    pub(crate) session_reissue_after: Duration,
    /// When an unused sidecar rests; `None` keeps it running.
    pub(crate) rest: Option<RestTiming>,
}

/// How often use of the sidecar is checked, and how long it must be unused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RestTiming {
    pub(crate) check_every: Duration,
    pub(crate) unused_for: Duration,
    /// Enough instead of `unused_for` for a sidecar nobody has needed since
    /// it was brought up: starting Ticketry is not use of T3.
    pub(crate) unneeded_for: Duration,
}

impl Default for SupervisorTiming {
    fn default() -> Self {
        Self {
            health_interval: Duration::from_secs(2),
            failed_polls_before_restart: 3,
            restart_base_delay: Duration::from_millis(100),
            restart_max_delay: Duration::from_millis(1600),
            max_restart_attempts: 5,
            give_up_probe: Duration::from_secs(60),
            ready_timeout: Duration::from_secs(30),
            descriptor_timeout: Duration::from_secs(2),
            // Sessions are issued for 24 h and replaced well before they lapse.
            session_reissue_after: Duration::from_secs(20 * 60 * 60),
            // Proposed values: a start takes about half a second.
            rest: Some(RestTiming {
                check_every: Duration::from_secs(10),
                unused_for: Duration::from_secs(30),
                unneeded_for: Duration::from_secs(4),
            }),
        }
    }
}

/// Where and how this profile runs its sidecar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatHostConfig {
    executable: PathBuf,
    port: u16,
    chat_host_dir: PathBuf,
    /// The pinned hash of an installed `t3`, checked before each spawn;
    /// `None` for the override, which is never hashed.
    executable_sha256: Option<String>,
    pub(crate) managed_policy_path: PathBuf,
    pub(crate) timing: SupervisorTiming,
    run_store: RunStore,
}

/// The Ticketry database a supervised endpoint reads run threads from. It is
/// not part of what makes two configurations the same sidecar.
#[derive(Clone, Default)]
struct RunStore(Option<sea_orm::DatabaseConnection>);

impl PartialEq for RunStore {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for RunStore {}

impl fmt::Debug for RunStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() { "attached" } else { "none" })
    }
}

/// Why the chat-host settings could not be used. Never carries a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatHostConfigError {
    ExecutableNotAbsolute,
    ExecutableMissing,
    BadPort,
    DataDirectoryNotAbsolute,
}

impl fmt::Display for ChatHostConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ExecutableNotAbsolute => "TICKETRY_T3_EXECUTABLE must be an absolute path",
            Self::ExecutableMissing => "TICKETRY_T3_EXECUTABLE does not name a file",
            Self::BadPort => "TICKETRY_T3_PORT must be a port between 1 and 65535",
            Self::DataDirectoryNotAbsolute => "the Ticketry data directory must be absolute",
        })
    }
}

impl std::error::Error for ChatHostConfigError {}

impl ChatHostConfig {
    /// Reads both variables. `Ok(None)` when no executable is set: chat host off.
    pub fn from_environment(data_dir: &Path) -> Result<Option<Self>, ChatHostConfigError> {
        Self::from_values(
            std::env::var_os(T3_EXECUTABLE_VARIABLE),
            std::env::var_os(T3_PORT_VARIABLE),
            data_dir,
        )
    }

    pub(crate) fn from_values(
        executable: Option<OsString>,
        port: Option<OsString>,
        data_dir: &Path,
    ) -> Result<Option<Self>, ChatHostConfigError> {
        let Some(executable) = executable.filter(|value| !value.is_empty()) else {
            return Ok(None);
        };
        let executable = PathBuf::from(executable);
        if !executable.is_absolute() {
            return Err(ChatHostConfigError::ExecutableNotAbsolute);
        }
        if !executable.is_file() {
            return Err(ChatHostConfigError::ExecutableMissing);
        }
        Self::new(executable, parse_port(port)?, data_dir).map(Some)
    }

    /// An installed `t3`, hashed against `executable_sha256` before each spawn.
    pub(crate) fn installed(
        executable: PathBuf,
        executable_sha256: String,
        port: u16,
        data_dir: &Path,
    ) -> Result<Self, ChatHostConfigError> {
        let mut config = Self::new(executable, port, data_dir)?;
        config.executable_sha256 = Some(executable_sha256);
        Ok(config)
    }

    /// A configuration for an explicit executable and port.
    pub fn new(
        executable: PathBuf,
        port: u16,
        data_dir: &Path,
    ) -> Result<Self, ChatHostConfigError> {
        if !data_dir.is_absolute() {
            return Err(ChatHostConfigError::DataDirectoryNotAbsolute);
        }
        if port == 0 {
            return Err(ChatHostConfigError::BadPort);
        }
        Ok(Self {
            executable,
            port,
            chat_host_dir: chat_host_dir(data_dir),
            executable_sha256: None,
            managed_policy_path: PathBuf::from(MANAGED_POLICY_PATH),
            timing: SupervisorTiming::default(),
            run_store: RunStore::default(),
        })
    }

    /// This configuration with the Ticketry database its supervised endpoint
    /// reads each chat run's thread from.
    pub fn with_run_store(mut self, database: sea_orm::DatabaseConnection) -> Self {
        self.run_store = RunStore(Some(database));
        self
    }

    pub(crate) fn run_store(&self) -> Option<&sea_orm::DatabaseConnection> {
        self.run_store.0.as_ref()
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// `http://127.0.0.1:<port>`, without a trailing slash.
    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The environment reserved by Ticketry's own T3 home before the
    /// supervisor is ready. A pairing must not attach this as another host.
    pub fn existing_home_environment_id(data_dir: &Path) -> Option<String> {
        crate::runtime_record::read_environment_id(&t3_home_in(&chat_host_dir(data_dir)))
    }

    /// The environment id of this profile's own T3 home, once it has one.
    pub fn home_environment_id(&self) -> Option<String> {
        crate::runtime_record::read_environment_id(&self.t3_home())
    }

    /// `T3CODE_HOME` for the sidecar and every CLI call.
    pub fn t3_home(&self) -> PathBuf {
        t3_home_in(&self.chat_host_dir)
    }

    /// The capped file the sidecar's stderr is appended to.
    pub fn stderr_log(&self) -> PathBuf {
        self.chat_host_dir.join("logs").join("sidecar.stderr.log")
    }

    pub(crate) fn executable(&self) -> &Path {
        &self.executable
    }

    pub(crate) fn expected_executable_sha256(&self) -> Option<&str> {
        self.executable_sha256.as_deref()
    }

    /// `<data-dir>/chat-host`.
    pub(crate) fn chat_host_folder(&self) -> &Path {
        &self.chat_host_dir
    }

    pub(crate) fn runtime_record_path(&self) -> PathBuf {
        self.t3_home().join("userdata").join("server-runtime.json")
    }

    /// The route a phone takes to this host, beside the T3 home.
    pub(crate) fn phone_route_path(&self) -> PathBuf {
        self.chat_host_dir.join("phone-route.json")
    }
}

/// `TICKETRY_T3_PORT`, or the default when it is unset or empty.
pub(crate) fn port_from_environment() -> Result<u16, ChatHostConfigError> {
    parse_port(std::env::var_os(T3_PORT_VARIABLE))
}

fn parse_port(port: Option<OsString>) -> Result<u16, ChatHostConfigError> {
    match port.filter(|value| !value.is_empty()) {
        None => Ok(T3_DEFAULT_PORT),
        Some(value) => value
            .to_str()
            .and_then(|text| text.trim().parse::<u16>().ok())
            .filter(|port| *port != 0)
            .ok_or(ChatHostConfigError::BadPort),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn executable() -> (tempfile::TempDir, OsString) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t3");
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        (dir, path.into_os_string())
    }

    #[test]
    fn unset_or_empty_executable_turns_the_host_off() {
        let data = Path::new("/data");
        assert_eq!(ChatHostConfig::from_values(None, None, data), Ok(None));
        assert_eq!(
            ChatHostConfig::from_values(Some(OsString::new()), None, data),
            Ok(None)
        );
    }

    #[test]
    fn the_port_defaults_and_a_bad_port_is_a_typed_error() {
        let (_dir, exe) = executable();
        let data = Path::new("/data");
        let config = ChatHostConfig::from_values(Some(exe.clone()), None, data)
            .unwrap()
            .unwrap();
        assert_eq!(config.port(), T3_DEFAULT_PORT);
        assert_eq!(config.origin(), "http://127.0.0.1:47830");
        let set = ChatHostConfig::from_values(Some(exe.clone()), Some("47331".into()), data)
            .unwrap()
            .unwrap();
        assert_eq!(set.port(), 47331);
        for bad in ["0", "70000", "port"] {
            assert_eq!(
                ChatHostConfig::from_values(Some(exe.clone()), Some(bad.into()), data),
                Err(ChatHostConfigError::BadPort),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_executable_must_be_an_absolute_file() {
        let data = Path::new("/data");
        assert_eq!(
            ChatHostConfig::from_values(Some("t3".into()), None, data),
            Err(ChatHostConfigError::ExecutableNotAbsolute)
        );
        assert_eq!(
            ChatHostConfig::from_values(Some("/no/such/t3".into()), None, data),
            Err(ChatHostConfigError::ExecutableMissing)
        );
    }

    #[test]
    fn the_home_and_log_are_inside_the_data_directory() {
        let (_dir, exe) = executable();
        let data = Path::new("/data/profile");
        let config = ChatHostConfig::from_values(Some(exe), None, data)
            .unwrap()
            .unwrap();
        assert_eq!(
            config.t3_home(),
            Path::new("/data/profile/chat-host/t3-home")
        );
        assert!(config.stderr_log().starts_with(data));
        assert!(config.runtime_record_path().starts_with(config.t3_home()));
        assert_eq!(
            config.phone_route_path(),
            Path::new("/data/profile/chat-host/phone-route.json")
        );
    }

    #[test]
    fn the_default_timing_is_the_designed_policy() {
        let timing = SupervisorTiming::default();
        assert_eq!(timing.health_interval, Duration::from_secs(2));
        assert_eq!(timing.failed_polls_before_restart, 3);
        assert_eq!(timing.restart_base_delay, Duration::from_millis(100));
        assert_eq!(timing.restart_max_delay, Duration::from_millis(1600));
        assert_eq!(timing.max_restart_attempts, 5);
        assert_eq!(timing.give_up_probe, Duration::from_secs(60));
    }
}

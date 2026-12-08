//! Which `t3` this launch runs, decided once in one order (D-41).
//!
//! 1. `TICKETRY_T3_EXECUTABLE` set and non-empty: the override, never
//!    downloaded or hashed; logged once.
//! 2. A record of the current pin: the installed version folder, pending the
//!    launch-time tree check.
//! 3. The development endpoint file (`TICKETRY_AGENT_CHAT_DEV`): chat views use
//!    it and no supervisor runs.
//! 4. A record of another version: an update is needed.
//! 5. Nothing: not installed.
//!
//! The decision is synchronous and reads only the variables and the record
//! files; the two sources never mix in one launch.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Once;

use crate::dev_endpoint::DEV_ENDPOINT_VARIABLE;
use crate::host_config::{port_from_environment, ChatHostConfig, ChatHostConfigError, T3_EXECUTABLE_VARIABLE};
use crate::install_layout::RuntimeLayout;
use crate::install_record::{read_record, RecordState};
use crate::release_pin::{t3_release_pin, T3ReleasePin};

/// Where this launch's chat host executable comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatHostExecutable {
    /// `TICKETRY_T3_EXECUTABLE`: external, not verified.
    Override(PathBuf),
    /// The installed pinned release.
    Installed { dir: PathBuf, executable: PathBuf },
    /// The Phase 1 development endpoint file: external, no supervisor.
    DevelopmentFile(PathBuf),
    /// Another version is installed; this pin's needs a download.
    UpdateNeeded { installed_version: String },
    NotInstalled,
}

static OVERRIDE_LOGGED: Once = Once::new();

impl ChatHostExecutable {
    /// Decides the source for `data_dir` from the environment and the records.
    pub fn resolve(data_dir: &Path) -> Self {
        let resolved = Self::resolve_with(
            std::env::var_os(T3_EXECUTABLE_VARIABLE),
            std::env::var_os(DEV_ENDPOINT_VARIABLE),
            &RuntimeLayout::for_data_dir(data_dir),
            t3_release_pin(),
        );
        if matches!(resolved, Self::Override(_)) {
            OVERRIDE_LOGGED.call_once(|| {
                eprintln!("[chat-host] executable: {T3_EXECUTABLE_VARIABLE} override, not verified");
            });
        }
        resolved
    }

    pub(crate) fn resolve_with(
        executable: Option<OsString>,
        development_file: Option<OsString>,
        layout: &RuntimeLayout,
        pin: &T3ReleasePin,
    ) -> Self {
        if let Some(path) = executable.filter(|value| !value.is_empty()) {
            return Self::Override(PathBuf::from(path));
        }
        let record = read_record(layout, pin);
        if let RecordState::Current(_) = record {
            let dir = layout.version_dir(&pin.version);
            let executable = dir.join(&pin.tree.executable);
            return Self::Installed { dir, executable };
        }
        if let Some(path) = development_file.filter(|value| !value.is_empty()) {
            return Self::DevelopmentFile(PathBuf::from(path));
        }
        match record {
            RecordState::OtherVersion(installed_version) => Self::UpdateNeeded { installed_version },
            _ => Self::NotInstalled,
        }
    }

    /// True for the sources Ticketry does not install: override and development file.
    pub fn is_external(&self) -> bool {
        matches!(self, Self::Override(_) | Self::DevelopmentFile(_))
    }
}

impl ChatHostConfig {
    /// The supervisor configuration for `source`, or `None` when no
    /// supervisor runs (development file, update needed, not installed). The
    /// port comes from `TICKETRY_T3_PORT`, else the default.
    pub fn for_executable(
        source: &ChatHostExecutable,
        data_dir: &Path,
    ) -> Result<Option<Self>, ChatHostConfigError> {
        match source {
            ChatHostExecutable::Override(path) => Self::from_values(
                Some(path.clone().into_os_string()),
                std::env::var_os(crate::host_config::T3_PORT_VARIABLE),
                data_dir,
            ),
            ChatHostExecutable::Installed { executable, .. } => Self::installed(
                executable.clone(),
                t3_release_pin().tree.executable_sha256.clone(),
                port_from_environment()?,
                data_dir,
            )
            .map(Some),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install_record::{write_record_atomically, InstallRecord, InstallSource};

    fn setup() -> (tempfile::TempDir, RuntimeLayout) {
        let dir = tempfile::tempdir().unwrap();
        let layout = RuntimeLayout::for_data_dir(dir.path());
        std::fs::create_dir_all(layout.versions()).unwrap();
        (dir, layout)
    }

    fn record(layout: &RuntimeLayout, version: &str) {
        let mut pin = t3_release_pin().clone();
        pin.version = version.into();
        write_record_atomically(layout, &InstallRecord::for_pin(&pin, InstallSource::Download)).unwrap();
    }

    fn resolve(layout: &RuntimeLayout, executable: Option<&str>, dev: Option<&str>) -> ChatHostExecutable {
        ChatHostExecutable::resolve_with(executable.map(Into::into), dev.map(Into::into), layout, t3_release_pin())
    }

    #[test]
    fn nothing_is_not_installed_and_another_version_needs_an_update() {
        let (_dir, layout) = setup();
        assert_eq!(resolve(&layout, None, None), ChatHostExecutable::NotInstalled);
        assert_eq!(resolve(&layout, Some(""), Some("")), ChatHostExecutable::NotInstalled);
        record(&layout, "0.1.13");
        assert_eq!(
            resolve(&layout, None, None),
            ChatHostExecutable::UpdateNeeded { installed_version: "0.1.13".into() }
        );
    }

    #[test]
    fn the_override_wins_over_an_install() {
        let (_dir, layout) = setup();
        record(&layout, &t3_release_pin().version);
        let source = resolve(&layout, Some("/opt/t3"), Some("/dev.json"));
        assert_eq!(source, ChatHostExecutable::Override("/opt/t3".into()));
        assert!(source.is_external());
    }

    #[test]
    fn an_install_wins_over_a_development_file() {
        let (_dir, layout) = setup();
        record(&layout, &t3_release_pin().version);
        let dir = layout.version_dir(&t3_release_pin().version);
        assert_eq!(
            resolve(&layout, None, Some("/dev.json")),
            ChatHostExecutable::Installed { executable: dir.join("t3"), dir }
        );
    }

    #[test]
    fn a_development_file_wins_when_nothing_current_is_installed() {
        let (_dir, layout) = setup();
        assert_eq!(resolve(&layout, None, Some("/dev.json")), ChatHostExecutable::DevelopmentFile("/dev.json".into()));
        record(&layout, "0.1.13");
        assert_eq!(resolve(&layout, None, Some("/dev.json")), ChatHostExecutable::DevelopmentFile("/dev.json".into()));
    }

    #[test]
    fn an_installed_source_configures_a_hashed_executable() {
        let (dir, layout) = setup();
        let installed = ChatHostExecutable::Installed {
            dir: layout.version_dir("0.1.14"),
            executable: layout.version_dir("0.1.14").join("t3"),
        };
        let config = ChatHostConfig::for_executable(&installed, dir.path()).unwrap().unwrap();
        assert_eq!(config.expected_executable_sha256(), Some(t3_release_pin().tree.executable_sha256.as_str()));
        for none in [ChatHostExecutable::NotInstalled, ChatHostExecutable::DevelopmentFile("/d".into())] {
            assert_eq!(ChatHostConfig::for_executable(&none, dir.path()), Ok(None));
        }
    }
}

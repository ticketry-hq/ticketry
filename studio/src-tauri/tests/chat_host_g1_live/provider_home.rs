//! Provider-home safety for the G1 gate (LLD D-1, U-21).
//!
//! T3-hosted providers run with the user's own homes. Codex writes a
//! `trust_level` entry for the scratch T3 project into `config.toml`, so a
//! Codex round holds a [`ConfigRestore`]: it snapshots the file before the
//! harness starts and writes the snapshot back byte for byte when dropped,
//! which also happens while a panicking test unwinds (not on SIGKILL).
//! Nothing here deletes anything: a file that did not exist at snapshot time
//! is left where Codex created it, with a warning. Claude's home is not
//! redirected (a scratch `CLAUDE_CONFIG_DIR` can sign the user out); its
//! transcript folders under `~/.claude/projects` are recorded in
//! g1-results.md instead.

use std::path::{Path, PathBuf};

/// Restores one file to the bytes it held when the guard was taken.
pub struct ConfigRestore {
    path: PathBuf,
    snapshot: Option<Vec<u8>>,
}

impl ConfigRestore {
    /// Snapshots `path`; an absent file is remembered as absent.
    pub fn snapshot(path: PathBuf) -> Self {
        let snapshot = match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("snapshot {} before the G1 gate: {error}", path.display()),
        };
        Self { path, snapshot }
    }

    /// The guard a G1 round needs: Codex's `config.toml` for `codex`, none
    /// for any other provider.
    pub fn for_provider(provider: &str) -> Option<Self> {
        (provider == "codex").then(|| Self::snapshot(codex_config_path()))
    }

    /// Writes the snapshot back when the file changed; `true` when it did.
    fn restore(&self) -> std::io::Result<bool> {
        let Some(snapshot) = &self.snapshot else {
            if self.path.exists() {
                eprintln!(
                    "G1: {} did not exist before the gate and was left in place; review it by hand",
                    self.path.display()
                );
            }
            return Ok(false);
        };
        match std::fs::read(&self.path) {
            Ok(current) if current == *snapshot => Ok(false),
            Ok(_) | Err(_) => std::fs::write(&self.path, snapshot).map(|()| true),
        }
    }
}

impl Drop for ConfigRestore {
    fn drop(&mut self) {
        match self.restore() {
            Ok(true) => eprintln!("G1: restored {} from its snapshot", self.path.display()),
            Ok(false) => {}
            Err(error) => eprintln!(
                "G1: could not restore {} from its snapshot: {error}",
                self.path.display()
            ),
        }
    }
}

/// `$CODEX_HOME/config.toml`, else `$HOME/.codex/config.toml`: the file the
/// sidecar's Codex reads, since the sidecar inherits this process's
/// environment.
fn codex_config_path() -> PathBuf {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(&std::env::var_os("HOME").expect("HOME is set")).join(".codex")
        });
    home.join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &[u8] = b"model = \"gpt\"\n\n[projects.\"/kept\"]\ntrust_level = \"trusted\"\n";

    #[test]
    fn g1_config_restore_writes_the_snapshot_back_byte_for_byte() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        std::fs::write(&path, ORIGINAL).unwrap();
        {
            let _restore = ConfigRestore::snapshot(path.clone());
            let mut changed = ORIGINAL.to_vec();
            changed.extend_from_slice(b"\n[projects.\"/tmp/x/repo\"]\ntrust_level = \"trusted\"\n");
            std::fs::write(&path, changed).unwrap();
        }
        assert_eq!(std::fs::read(&path).unwrap(), ORIGINAL);
    }

    #[test]
    fn g1_config_restore_runs_when_the_gate_panics() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        std::fs::write(&path, ORIGINAL).unwrap();
        let inside = path.clone();
        let outcome = std::panic::catch_unwind(move || {
            let _restore = ConfigRestore::snapshot(inside.clone());
            std::fs::write(&inside, b"overwritten").unwrap();
            panic!("a G1 check failed mid-gate");
        });
        assert!(outcome.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), ORIGINAL);
    }

    #[test]
    fn g1_config_restore_leaves_a_file_that_was_absent_and_an_unchanged_one() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        {
            let _restore = ConfigRestore::snapshot(path.clone());
            std::fs::write(&path, b"created by the provider").unwrap();
        }
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"created by the provider",
            "never deletes"
        );

        let restore = ConfigRestore::snapshot(path.clone());
        assert!(!restore.restore().unwrap(), "unchanged: nothing written");
    }

    #[test]
    fn g1_config_restore_is_only_for_codex() {
        assert!(ConfigRestore::for_provider("claude").is_none());
    }
}

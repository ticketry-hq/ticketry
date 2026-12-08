//! The two run-time checks of an installed release (D-38).
//!
//! Once per launch the whole installed tree is re-read against the pin: the
//! same entry set, sizes, masked modes and digest. Before every serve spawn
//! `t3` alone is re-hashed against the pinned `executableSha256`. Neither
//! repairs anything: a failure is reported as damaged, and Reinstall is a
//! person's click.

use std::path::{Path, PathBuf};

use crate::install_layout::RuntimeLayout;
use crate::install_record::{read_record, RecordState};
use crate::release_pin::{t3_release_pin, T3ReleasePin};
use crate::tree_digest::{hash_file, hex, verify_installed_tree};

/// What the launch-time tree check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchCheck {
    /// The tree matches the pin; the version folder it checked.
    Installed(PathBuf),
    /// No current record, or the tree differs from the pin; says what differed.
    Damaged(String),
}

/// Checks the installed tree of `data_dir` against this build's pin.
/// Blocking: reads and hashes every file, so run it on a blocking thread.
pub fn verify_installation_at_launch(data_dir: &Path) -> LaunchCheck {
    check_installation(&RuntimeLayout::for_data_dir(data_dir), t3_release_pin())
}

pub(crate) fn check_installation(layout: &RuntimeLayout, pin: &T3ReleasePin) -> LaunchCheck {
    if !matches!(read_record(layout, pin), RecordState::Current(_)) {
        return LaunchCheck::Damaged("no install record for the pinned version".into());
    }
    let dir = layout.version_dir(&pin.version);
    match verify_installed_tree(&dir, &pin.tree) {
        Ok(()) => LaunchCheck::Installed(dir),
        Err(mismatch) => LaunchCheck::Damaged(mismatch.to_string()),
    }
}

/// The installed `t3` no longer hashes to the pinned value.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ExecutableChanged;

/// Re-hashes `executable` before a spawn. Blocking.
pub(crate) fn verify_executable_before_spawn(executable: &Path, sha256: &str) -> Result<(), ExecutableChanged> {
    match hash_file(executable) {
        Ok(digest) if hex(&digest) == sha256 => Ok(()),
        _ => Err(ExecutableChanged),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::install_record::{write_record_atomically, InstallRecord, InstallSource};
    use crate::tree_digest::list_installed_tree;

    /// A small installed release under `data_dir` with a pin that describes
    /// it exactly, as an install would leave it (read-only, recorded).
    pub(crate) fn fixture_install(data_dir: &Path) -> (RuntimeLayout, T3ReleasePin) {
        let layout = RuntimeLayout::for_data_dir(data_dir);
        let mut pin = t3_release_pin().clone();
        pin.version = "9.9.9".into();
        let dir = layout.version_dir(&pin.version);
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::write(dir.join("t3"), "#!/bin/sh\necho t3\n").unwrap();
        fs::write(dir.join("lib/a.node"), "native").unwrap();
        fs::set_permissions(dir.join("t3"), fs::Permissions::from_mode(0o555)).unwrap();
        fs::set_permissions(dir.join("lib/a.node"), fs::Permissions::from_mode(0o444)).unwrap();
        let listing = list_installed_tree(&dir).unwrap();
        pin.tree.files = listing.files();
        pin.tree.directories = listing.directories();
        pin.tree.bytes = listing.bytes();
        pin.tree.digest = listing.digest();
        pin.tree.executable_sha256 = listing.file_sha256("t3").unwrap();
        write_record_atomically(&layout, &InstallRecord::for_pin(&pin, InstallSource::Download)).unwrap();
        (layout, pin)
    }

    fn flip_a_byte(path: &Path) {
        fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
        let mut bytes = fs::read(path).unwrap();
        bytes[0] ^= 1;
        fs::write(path, bytes).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o555)).unwrap();
    }

    #[test]
    fn an_intact_install_passes_both_checks() {
        let data = tempfile::tempdir().unwrap();
        let (layout, pin) = fixture_install(data.path());
        let dir = layout.version_dir(&pin.version);
        assert_eq!(check_installation(&layout, &pin), LaunchCheck::Installed(dir.clone()));
        assert_eq!(verify_executable_before_spawn(&dir.join("t3"), &pin.tree.executable_sha256), Ok(()));
    }

    #[test]
    fn a_flipped_byte_fails_both_checks() {
        let data = tempfile::tempdir().unwrap();
        let (layout, pin) = fixture_install(data.path());
        let t3 = layout.version_dir(&pin.version).join("t3");
        flip_a_byte(&t3);
        assert!(matches!(check_installation(&layout, &pin), LaunchCheck::Damaged(_)));
        assert_eq!(verify_executable_before_spawn(&t3, &pin.tree.executable_sha256), Err(ExecutableChanged));
    }

    #[test]
    fn no_record_is_damaged() {
        let data = tempfile::tempdir().unwrap();
        let (layout, pin) = fixture_install(data.path());
        fs::remove_file(layout.record_path(&pin.version)).unwrap();
        assert!(matches!(check_installation(&layout, &pin), LaunchCheck::Damaged(_)));
    }
}

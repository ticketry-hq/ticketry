//! Every path under `<data-dir>/chat-host/runtime`, and its cleanup (D-34).
//!
//! ```text
//! runtime/downloads/<asset>.partial, .partial.json, .import
//! runtime/staging-<hex>/        an unpack in progress
//! runtime/trash-<hex>/          a folder on its way out
//! runtime/versions/<v>/         an installed, read-only tree
//! runtime/versions/<v>.json     its install record
//! ```
//!
//! Leftovers of a crash or an older pin are collected when the installer is
//! built and before each install; other version folders only after the new
//! version has reached Ready (D-48).

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::archive_import;
use crate::archive_unpack::remove_tree;
use crate::host_config::chat_host_dir;
use crate::download_partial::PartialPaths;
use crate::install_record::{
    read_record, remove_record, write_record_atomically, InstallRecord, InstallSource, RecordState,
};
use crate::release_pin::{ReleaseAsset, T3ReleasePin};

/// Head room kept free beyond the archive and the tree (D-45).
pub(crate) const SPACE_MARGIN: u64 = 64 << 20;

/// The paths of one data directory's installed runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RuntimeLayout {
    root: PathBuf,
}

impl RuntimeLayout {
    /// `<chat-host>/runtime`.
    pub(crate) fn new(chat_host_dir: &Path) -> Self {
        Self { root: chat_host_dir.join("runtime") }
    }

    pub(crate) fn for_data_dir(data_dir: &Path) -> Self {
        Self::new(&chat_host_dir(data_dir))
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn downloads(&self) -> PathBuf {
        self.root.join("downloads")
    }

    pub(crate) fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub(crate) fn version_dir(&self, version: &str) -> PathBuf {
        self.versions().join(version)
    }

    pub(crate) fn record_path(&self, version: &str) -> PathBuf {
        self.versions().join(format!("{version}.json"))
    }

    pub(crate) fn import_path(&self, asset: &ReleaseAsset) -> PathBuf {
        archive_import::import_path(&self.downloads(), asset)
    }

    /// A fresh `staging-<hex>` path; not created.
    pub(crate) fn new_staging_dir(&self) -> PathBuf {
        self.root.join(format!("staging-{}", random_hex()))
    }

    /// A fresh `trash-<hex>` path; not created.
    pub(crate) fn new_trash_dir(&self) -> PathBuf {
        self.root.join(format!("trash-{}", random_hex()))
    }
}

/// Eight random bytes as a fixed-width lowercase hex suffix.
fn random_hex() -> String {
    format!("{:016x}", rand::random::<u64>())
}

/// Removes staging and trash folders, imports, downloads of any other asset,
/// and the pin's own partial once a valid record of the pin exists.
pub(crate) fn collect_leftovers(layout: &RuntimeLayout, pin: &T3ReleasePin) -> io::Result<()> {
    if let Ok(entries) = fs::read_dir(layout.root()) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("staging-") || name.starts_with("trash-") {
                remove_tree(&entry.path())?;
            }
        }
    }
    let installed = matches!(read_record(layout, pin), RecordState::Current(_));
    let ours = |name: &str| {
        name.strip_prefix(pin.asset.name.as_str())
            .is_some_and(|rest| rest == ".partial" || rest == ".partial.json")
    };
    if let Ok(entries) = fs::read_dir(layout.downloads()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if installed || !ours(&name) {
                remove_entry(&entry.path())?;
            }
        }
    }
    Ok(())
}

fn remove_entry(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        remove_tree(path)
    } else {
        fs::remove_file(path)
    }
}

/// Deletes every version folder and record except `keep`'s (made writable first).
pub(crate) fn remove_other_versions(layout: &RuntimeLayout, keep: &str) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(layout.versions()) else {
        return Ok(());
    };
    let kept_record = format!("{keep}.json");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != keep && name != kept_record {
            remove_entry(&entry.path())?;
        }
    }
    Ok(())
}

/// The canonical `versions/*/<executable>` paths: every `t3` Ticketry installed.
pub(crate) fn managed_executables(layout: &RuntimeLayout, executable: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(layout.versions()) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.path().join(executable).canonicalize().ok())
        .collect()
}

/// Trash any existing version folder, rename the staging folder into place,
/// write the record, and delete the import and, after a download, the
/// partial. A file install never touches a paused partial (D-42); the next
/// leftover collection removes it beside the new record.
pub(crate) fn replace_version(layout: &RuntimeLayout, pin: &T3ReleasePin, staging: &Path, source: InstallSource) -> io::Result<()> {
    remove_record(layout, &pin.version)?;
    let target = layout.version_dir(&pin.version);
    if fs::symlink_metadata(&target).is_ok() {
        // Moving a folder to another parent needs write permission on it.
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700))?;
        let trash = layout.new_trash_dir();
        fs::rename(&target, &trash)?;
        remove_tree(&trash)?;
    }
    fs::create_dir_all(layout.versions())?;
    fs::rename(staging, &target)?;
    fs::set_permissions(&target, fs::Permissions::from_mode(0o555))?;
    File::open(layout.versions())?.sync_all()?;
    write_record_atomically(layout, &InstallRecord::for_pin(pin, source))?;
    if source == InstallSource::Download {
        PartialPaths::new(&layout.downloads(), &pin.asset).remove();
    }
    let _ = fs::remove_file(layout.import_path(&pin.asset));
    Ok(())
}

/// Free bytes for this user on the file system holding `path`.
pub(crate) fn available_bytes(path: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
    // SAFETY: an all-zero statvfs is a valid out-parameter.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `name` is NUL-terminated and `stats` is writable.
    if unsafe { libc::statvfs(name.as_ptr(), &mut stats) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64))
}

/// `(B − partial) + tree bytes + 64 MiB` (D-45).
pub(crate) fn space_needed(pin: &T3ReleasePin, partial_bytes: u64) -> u64 {
    pin.asset.bytes.saturating_sub(partial_bytes) + pin.tree.bytes + SPACE_MARGIN
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::install_record::{write_record_atomically, InstallRecord, InstallSource};
    use crate::release_pin::t3_release_pin;

    fn layout() -> (tempfile::TempDir, RuntimeLayout) {
        let dir = tempfile::tempdir().unwrap();
        let layout = RuntimeLayout::for_data_dir(dir.path());
        fs::create_dir_all(layout.versions()).unwrap();
        fs::create_dir_all(layout.downloads()).unwrap();
        (dir, layout)
    }

    fn read_only_tree(root: &Path) {
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::write(root.join("lib/a"), "a").unwrap();
        fs::write(root.join("t3"), "t3").unwrap();
        for path in [root.join("lib/a"), root.join("t3")] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o444)).unwrap();
        }
        for path in [root.join("lib"), root.to_path_buf()] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o555)).unwrap();
        }
    }

    #[test]
    fn paths_follow_the_layout() {
        let layout = RuntimeLayout::for_data_dir(Path::new("/data"));
        assert_eq!(layout.root(), Path::new("/data/chat-host/runtime"));
        assert_eq!(layout.version_dir("0.1.14"), Path::new("/data/chat-host/runtime/versions/0.1.14"));
        assert_eq!(layout.record_path("0.1.14"), Path::new("/data/chat-host/runtime/versions/0.1.14.json"));
        let asset = &t3_release_pin().asset;
        assert_eq!(layout.import_path(asset), layout.downloads().join(format!("{}.import", asset.name)));
    }

    #[test]
    fn temporary_directories_use_fresh_lowercase_hex_suffixes() {
        let layout = RuntimeLayout::for_data_dir(Path::new("/data"));
        for (prefix, first, second) in [
            ("staging-", layout.new_staging_dir(), layout.new_staging_dir()),
            ("trash-", layout.new_trash_dir(), layout.new_trash_dir()),
        ] {
            assert_ne!(first, second);
            assert_eq!(first.parent(), Some(layout.root()));
            let name = first.file_name().unwrap().to_str().unwrap();
            let suffix = name.strip_prefix(prefix).unwrap();
            assert_eq!(suffix.len(), 16);
            assert!(suffix.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{name}");
        }
    }

    #[test]
    fn a_read_only_tree_is_removed() {
        let (_dir, layout) = layout();
        let trash = layout.new_trash_dir();
        read_only_tree(&trash);
        remove_tree(&trash).unwrap();
        assert!(!trash.exists());
    }

    #[test]
    fn other_versions_go_and_the_named_one_stays() {
        let (_dir, layout) = layout();
        for version in ["0.1.13", "0.1.14"] {
            read_only_tree(&layout.version_dir(version));
            fs::write(layout.record_path(version), "{}").unwrap();
        }
        remove_other_versions(&layout, "0.1.14").unwrap();
        assert!(layout.version_dir("0.1.14").join("t3").exists());
        assert!(layout.record_path("0.1.14").exists());
        assert!(!layout.version_dir("0.1.13").exists());
        assert!(!layout.record_path("0.1.13").exists());
        let found = managed_executables(&layout, "t3");
        assert_eq!(found, vec![layout.version_dir("0.1.14").join("t3").canonicalize().unwrap()]);
    }

    #[test]
    fn leftovers_are_collected_and_the_current_partial_is_kept() {
        let (_dir, layout) = layout();
        let pin = t3_release_pin();
        let name = &pin.asset.name;
        read_only_tree(&layout.new_staging_dir());
        read_only_tree(&layout.new_trash_dir());
        let downloads = layout.downloads();
        for file in [format!("{name}.partial"), format!("{name}.partial.json"), format!("{name}.import"), "t3-0.1.13-darwin-arm64.tar.gz.partial".into()] {
            fs::write(downloads.join(file), "x").unwrap();
        }
        collect_leftovers(&layout, pin).unwrap();
        let mut left: Vec<String> = fs::read_dir(&downloads).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, vec![format!("{name}.partial"), format!("{name}.partial.json")]);
        let root: Vec<_> = fs::read_dir(layout.root()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(root.len(), 2, "only downloads and versions remain: {root:?}");
        write_record_atomically(&layout, &InstallRecord::for_pin(pin, InstallSource::Download)).unwrap();
        collect_leftovers(&layout, pin).unwrap();
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 0, "a partial beside a valid record goes");
    }

    #[test]
    fn free_space_is_measured_and_the_need_follows_the_partial() {
        let dir = tempfile::tempdir().unwrap();
        assert!(available_bytes(dir.path()).unwrap() > 0);
        let pin = t3_release_pin();
        assert_eq!(space_needed(pin, 0), pin.asset.bytes + pin.tree.bytes + SPACE_MARGIN);
        assert_eq!(space_needed(pin, pin.asset.bytes), pin.tree.bytes + SPACE_MARGIN);
    }
}

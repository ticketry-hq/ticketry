//! The install record, `versions/<version>.json`, written atomically (D-37).
//!
//! A record says a version folder was completed by an install: the folder is
//! renamed into place first, then the record is written to a temporary file,
//! fsynced, renamed and the folder fsynced. It is not proof of integrity by
//! itself; every launch re-verifies the tree against the pin (D-38).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;

use serde::{Deserialize, Serialize};

use crate::install_layout::RuntimeLayout;
use crate::release_pin::T3ReleasePin;

/// Where an installed archive came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallSource {
    /// Downloaded from the pinned release URL.
    Download,
    /// Chosen by a person with Install from a file.
    File,
}

/// What an install recorded about its version folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InstallRecord {
    pub(crate) version: String,
    pub(crate) archive_sha256: String,
    pub(crate) tree_digest: String,
    pub(crate) executable_sha256: String,
    /// RFC 3339.
    pub(crate) installed_at: String,
    pub(crate) source: InstallSource,
}

impl InstallRecord {
    pub(crate) fn for_pin(pin: &T3ReleasePin, source: InstallSource) -> Self {
        Self {
            version: pin.version.clone(),
            archive_sha256: pin.asset.sha256.clone(),
            tree_digest: pin.tree.digest.clone(),
            executable_sha256: pin.tree.executable_sha256.clone(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            source,
        }
    }

    fn matches(&self, pin: &T3ReleasePin) -> bool {
        self.version == pin.version
            && self.archive_sha256 == pin.asset.sha256
            && self.tree_digest == pin.tree.digest
            && self.executable_sha256 == pin.tree.executable_sha256
    }
}

/// What the records under `versions/` say about the pinned release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RecordState {
    /// A readable record of exactly the current pin.
    Current(InstallRecord),
    /// No current record, but one for another version: an update is needed.
    OtherVersion(String),
    /// Nothing usable; a corrupt record counts as absent.
    Absent,
}

fn read_one(layout: &RuntimeLayout, version: &str) -> Option<InstallRecord> {
    let text = fs::read(layout.record_path(version)).ok()?;
    let record: InstallRecord = serde_json::from_slice(&text).ok()?;
    (record.version == version).then_some(record)
}

/// The current pin's record, else the newest-named record of another version.
pub(crate) fn read_record(layout: &RuntimeLayout, pin: &T3ReleasePin) -> RecordState {
    if let Some(record) = read_one(layout, &pin.version) {
        if record.matches(pin) {
            return RecordState::Current(record);
        }
    }
    let Ok(entries) = fs::read_dir(layout.versions()) else {
        return RecordState::Absent;
    };
    let mut others: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .filter(|version| *version != pin.version && read_one(layout, version).is_some())
        .collect();
    others.sort();
    others.pop().map_or(RecordState::Absent, RecordState::OtherVersion)
}

/// Writes the record to a temporary file, fsyncs, renames, fsyncs `versions/`.
pub(crate) fn write_record_atomically(layout: &RuntimeLayout, record: &InstallRecord) -> io::Result<()> {
    let path = layout.record_path(&record.version);
    let temporary = path.with_extension("json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(record).map_err(io::Error::other)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, &path)?;
    File::open(layout.versions())?.sync_all()
}

/// Deletes a version's record; a missing record is not an error.
pub(crate) fn remove_record(layout: &RuntimeLayout, version: &str) -> io::Result<()> {
    match fs::remove_file(layout.record_path(version)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_pin::t3_release_pin;

    fn layout() -> (tempfile::TempDir, RuntimeLayout) {
        let dir = tempfile::tempdir().unwrap();
        let layout = RuntimeLayout::new(dir.path());
        fs::create_dir_all(layout.versions()).unwrap();
        (dir, layout)
    }

    #[test]
    fn a_written_record_reads_back_as_current() {
        let (_dir, layout) = layout();
        let pin = t3_release_pin();
        let record = InstallRecord::for_pin(pin, InstallSource::File);
        write_record_atomically(&layout, &record).unwrap();
        assert_eq!(read_record(&layout, pin), RecordState::Current(record));
        let text = fs::read_to_string(layout.record_path(&pin.version)).unwrap();
        for key in ["archiveSha256", "treeDigest", "executableSha256", "installedAt", "\"file\""] {
            assert!(text.contains(key), "{key} in {text}");
        }
        assert!(!layout.record_path(&pin.version).with_extension("json.tmp").exists());
    }

    #[test]
    fn another_versions_record_reads_as_an_update() {
        let (_dir, layout) = layout();
        let mut older = t3_release_pin().clone();
        older.version = "0.1.13".into();
        write_record_atomically(&layout, &InstallRecord::for_pin(&older, InstallSource::Download)).unwrap();
        assert_eq!(read_record(&layout, t3_release_pin()), RecordState::OtherVersion("0.1.13".into()));
    }

    #[test]
    fn a_corrupt_or_stale_record_reads_as_absent() {
        let (_dir, layout) = layout();
        let pin = t3_release_pin();
        fs::write(layout.record_path(&pin.version), "{not json").unwrap();
        assert_eq!(read_record(&layout, pin), RecordState::Absent);
        let mut stale = InstallRecord::for_pin(pin, InstallSource::Download);
        stale.tree_digest = "0".repeat(64);
        write_record_atomically(&layout, &stale).unwrap();
        assert_eq!(read_record(&layout, pin), RecordState::Absent);
        remove_record(&layout, &pin.version).unwrap();
        remove_record(&layout, &pin.version).unwrap();
    }
}

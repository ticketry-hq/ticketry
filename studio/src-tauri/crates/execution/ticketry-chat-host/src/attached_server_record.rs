//! Independent root sign-ins to attached T3 environments. Each record is
//! written with owner-only permissions under the Ticketry data directory.
//!
//! The type written to disk is private to this module. Callers get
//! [`AttachedServerRecord`], whose bearer is a [`BearerToken`] and whose
//! `Debug` leaves it out, and [`AttachedConnection`], the public view with no
//! secret field at all. Nothing here is reachable through GraphQL.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::host_config::chat_host_dir;
use crate::private_file::{read_if_present, remove_if_present, write_private};
use crate::secret::BearerToken;

/// What may be shown about the attached server: no credential.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedConnection {
    pub origin: String,
    pub environment_id: String,
    pub server_version: String,
    pub protocol: u32,
    pub scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub connected_at: DateTime<Utc>,
}

/// The saved sign-in, with its bearer held as a secret.
#[derive(Clone)]
pub(crate) struct AttachedServerRecord {
    pub(crate) connection: AttachedConnection,
    pub(crate) bearer: BearerToken,
}

impl fmt::Debug for AttachedServerRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttachedServerRecord")
            .field("connection", &self.connection)
            .finish_non_exhaustive()
    }
}

/// The file's shape. Private: only this module turns it into a record.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredRecord {
    origin: String,
    environment_id: String,
    bearer: String,
    scopes: Vec<String>,
    expires_at: DateTime<Utc>,
    server_version: String,
    protocol: u32,
    connected_at: DateTime<Utc>,
}

/// Why the saved record could not be used.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RecordError {
    /// The file exists but could not be read or parsed.
    Unreadable,
}

fn record_path(data_dir: &Path) -> PathBuf {
    chat_host_dir(data_dir).join("attached-server.json")
}

fn records_folder(data_dir: &Path) -> PathBuf {
    chat_host_dir(data_dir).join("attached-servers")
}

fn environment_path(data_dir: &Path, environment_id: &str) -> PathBuf {
    let name = format!("{:x}.json", Sha256::digest(environment_id.as_bytes()));
    records_folder(data_dir).join(name)
}

/// The most recent attached connection used by the compatibility page.
pub(crate) fn read_record(data_dir: &Path) -> Result<Option<AttachedServerRecord>, RecordError> {
    let _writes = record_writes();
    saved_records(data_dir).map(|mut records| records.pop())
}

pub(crate) fn read_environment_record(
    data_dir: &Path,
    environment_id: &str,
) -> Result<Option<AttachedServerRecord>, RecordError> {
    let _writes = record_writes();
    let path = environment_path(data_dir, environment_id);
    if let Some(record) = read_path(&path)? {
        return expected_environment(record, environment_id).map(Some);
    }
    migrate_legacy(data_dir)?;
    read_path(&path)?
        .map(|record| expected_environment(record, environment_id))
        .transpose()
}

fn expected_environment(
    record: AttachedServerRecord,
    environment_id: &str,
) -> Result<AttachedServerRecord, RecordError> {
    if record.connection.environment_id != environment_id {
        return Err(RecordError::Unreadable);
    }
    Ok(record)
}

fn read_path(path: &Path) -> Result<Option<AttachedServerRecord>, RecordError> {
    let Some(bytes) = read_if_present(path).map_err(|_| RecordError::Unreadable)? else {
        return Ok(None);
    };
    let stored: StoredRecord =
        serde_json::from_slice(&bytes).map_err(|_| RecordError::Unreadable)?;
    Ok(Some(AttachedServerRecord {
        connection: AttachedConnection {
            origin: stored.origin,
            environment_id: stored.environment_id,
            server_version: stored.server_version,
            protocol: stored.protocol,
            scopes: stored.scopes,
            expires_at: stored.expires_at,
            connected_at: stored.connected_at,
        },
        bearer: BearerToken::new(stored.bearer),
    }))
}

fn migrate_legacy(data_dir: &Path) -> Result<(), RecordError> {
    let path = record_path(data_dir);
    let Some(record) = read_path(&path)? else {
        return Ok(());
    };
    let new_path = environment_path(data_dir, &record.connection.environment_id);
    if read_path(&new_path)?.is_none() {
        store_record(data_dir, &record).map_err(|_| RecordError::Unreadable)?;
    }
    remove_if_present(&path).map_err(|_| RecordError::Unreadable)
}

fn saved_records(data_dir: &Path) -> Result<Vec<AttachedServerRecord>, RecordError> {
    // A corrupt legacy file cannot take healthy scoped records offline.
    let legacy = migrate_legacy(data_dir);
    let entries = match std::fs::read_dir(records_folder(data_dir)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return legacy.map(|()| Vec::new());
        }
        Err(_) => return Err(RecordError::Unreadable),
    };
    let mut records = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension() != Some(std::ffi::OsStr::new("json")) {
            continue;
        }
        if let Ok(Some(record)) = read_path(&path) {
            if path == environment_path(data_dir, &record.connection.environment_id) {
                records.push(record);
            }
        }
    }
    records.sort_by(|a, b| {
        (a.connection.connected_at, &a.connection.environment_id)
            .cmp(&(b.connection.connected_at, &b.connection.environment_id))
    });
    Ok(records)
}

/// Serializes this process's writes and removals of the record, so a
/// conditional write cannot interleave with a Disconnect or a new link.
static RECORD_WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn record_writes() -> std::sync::MutexGuard<'static, ()> {
    RECORD_WRITES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Saves `record`, replacing any earlier one.
pub(crate) fn write_record(data_dir: &Path, record: &AttachedServerRecord) -> io::Result<()> {
    let _writes = record_writes();
    store_record(data_dir, record)
}

/// Saves `new` only while the saved record is still `read` (same
/// connection and sign-in); false, writing nothing, when it was replaced or
/// removed meanwhile.
pub(crate) fn write_record_if_unchanged(
    data_dir: &Path,
    read: &AttachedServerRecord,
    new: &AttachedServerRecord,
) -> io::Result<bool> {
    let _writes = record_writes();
    if read.connection.environment_id != new.connection.environment_id {
        return Ok(false);
    }
    let path = environment_path(data_dir, &read.connection.environment_id);
    let unchanged = matches!(read_path(&path), Ok(Some(current))
        if current.connection == read.connection
            && current.bearer.expose_for_header() == read.bearer.expose_for_header());
    if unchanged {
        store_record(data_dir, new)?;
    }
    Ok(unchanged)
}

fn store_record(data_dir: &Path, record: &AttachedServerRecord) -> io::Result<()> {
    let connection = &record.connection;
    let stored = StoredRecord {
        origin: connection.origin.clone(),
        environment_id: connection.environment_id.clone(),
        bearer: record.bearer.expose_for_header().to_owned(),
        scopes: connection.scopes.clone(),
        expires_at: connection.expires_at,
        server_version: connection.server_version.clone(),
        protocol: connection.protocol,
        connected_at: connection.connected_at,
    };
    let bytes = serde_json::to_vec(&stored).map_err(io::Error::other)?;
    write_private(
        &environment_path(data_dir, &connection.environment_id),
        &bytes,
    )
}

/// What may be shown about the saved connection; `None` when none is saved
/// or the file cannot be read.
pub fn saved_connection(data_dir: &Path) -> Option<AttachedConnection> {
    read_record(data_dir)
        .ok()
        .flatten()
        .map(|record| record.connection)
}

/// Public status rows carry connection identity and metadata only.
pub fn saved_connections(data_dir: &Path) -> Vec<AttachedConnection> {
    let _writes = record_writes();
    saved_records(data_dir)
        .unwrap_or_default()
        .into_iter()
        .map(|record| record.connection)
        .collect()
}

/// Forgets one environment. Existing peers retain their files and sessions.
pub(crate) fn delete_environment_record(data_dir: &Path, id: &str) -> io::Result<()> {
    let _writes = record_writes();
    let path = environment_path(data_dir, id);
    if let Ok(Some(legacy)) = read_path(&record_path(data_dir)) {
        if legacy.connection.environment_id == id {
            remove_if_present(&record_path(data_dir))?;
        }
    }
    remove_if_present(&path)
}

#[cfg(test)]
pub(crate) fn delete_record(data_dir: &Path) -> io::Result<()> {
    if let Some(connection) = saved_connection(data_dir) {
        delete_environment_record(data_dir, &connection.environment_id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const SENTINEL: &str = "SENTINEL-root-bearer-7f3a";

    /// Review finding: the S9 search writes its new origin only over the
    /// record it read, so a Disconnect or a new link in between wins.
    #[test]
    fn a_conditional_write_never_replaces_a_changed_or_removed_record() {
        let dir = tempfile::tempdir().unwrap();
        let read = record();
        let mut moved = read.clone();
        moved.connection.origin = "http://127.0.0.1:47341".to_owned();
        write_record(dir.path(), &read).unwrap();
        assert!(write_record_if_unchanged(dir.path(), &read, &moved).unwrap());
        assert_eq!(
            read_record(dir.path()).unwrap().unwrap().connection.origin,
            moved.connection.origin
        );

        // Removed meanwhile (Disconnect): nothing comes back.
        delete_record(dir.path()).unwrap();
        assert!(!write_record_if_unchanged(dir.path(), &moved, &read).unwrap());
        assert!(read_record(dir.path()).unwrap().is_none());

        // Replaced meanwhile (a new link): the new one stays.
        let mut relinked = read.clone();
        relinked.bearer = BearerToken::new("SENTINEL-new-link".to_owned());
        write_record(dir.path(), &relinked).unwrap();
        assert!(!write_record_if_unchanged(dir.path(), &read, &moved).unwrap());
        assert_eq!(
            read_record(dir.path())
                .unwrap()
                .unwrap()
                .bearer
                .expose_for_header(),
            "SENTINEL-new-link"
        );
    }

    fn record() -> AttachedServerRecord {
        let at = DateTime::parse_from_rfc3339("2026-12-09T02:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        AttachedServerRecord {
            connection: AttachedConnection {
                origin: "http://127.0.0.1:47340".to_owned(),
                environment_id: "env-a".to_owned(),
                server_version: "0.1.14".to_owned(),
                protocol: 1,
                scopes: vec!["orchestration:read".to_owned()],
                expires_at: at + chrono::Duration::days(30),
                connected_at: at,
            },
            bearer: BearerToken::new(SENTINEL.to_owned()),
        }
    }

    #[test]
    fn attached_record_round_trips_with_mode_0600() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_record(dir.path()).unwrap().is_none());
        write_record(dir.path(), &record()).unwrap();
        let read = read_record(dir.path()).unwrap().unwrap();
        assert_eq!(read.connection, record().connection);
        assert_eq!(read.bearer.expose_for_header(), SENTINEL);
        let path = environment_path(dir.path(), &read.connection.environment_id);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        delete_record(dir.path()).unwrap();
        assert!(read_record(dir.path()).unwrap().is_none());
        delete_record(dir.path()).unwrap();
    }

    #[test]
    fn attached_record_never_shows_its_bearer() {
        let record = record();
        assert!(!format!("{record:?}").contains(SENTINEL));
        assert!(!format!("{:?}", record.connection).contains(SENTINEL));
        let public = serde_json::to_string(&record.connection).unwrap();
        assert!(!public.contains(SENTINEL));
        assert!(public.contains(r#""serverVersion":"0.1.14""#));
    }

    #[test]
    fn attached_record_an_unparsable_file_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let path = record_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{").unwrap();
        assert_eq!(
            read_record(dir.path()).unwrap_err(),
            RecordError::Unreadable
        );
    }
}

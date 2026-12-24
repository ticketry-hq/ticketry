//! The phones this Mac accepts, kept in `phone-link.json`.
//!
//! A phone's sign-in is stored only as its SHA-256. The file is owner-only
//! and replaced whole, so a crash leaves the old list or the new one. Each
//! phone also has a signal, never written, that ends its open streams the
//! moment it is removed.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::admission::same_bytes;

const FILE_NAME: &str = "phone-link.json";

/// One paired phone as Settings shows it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedPhone {
    pub id: String,
    pub name: String,
    /// RFC 3339.
    pub paired_at: String,
    /// RFC 3339, to the minute or so; absent until the first call.
    pub last_seen_at: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    id: String,
    name: String,
    token_sha256: String,
    paired_at: String,
    last_seen_at: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkFile {
    enabled: bool,
    mac_id: String,
    #[serde(default)]
    devices: Vec<Device>,
}

/// The phone behind one admitted request.
#[derive(Clone)]
pub(crate) struct AdmittedPhone {
    /// Fires when the phone is removed.
    pub(crate) removed: CancellationToken,
}

/// A phone just paired; the token is told once and never kept.
pub(crate) struct NewPhone {
    pub(crate) id: String,
    pub(crate) token: String,
}

struct Devices {
    file: LinkFile,
    signals: HashMap<String, CancellationToken>,
}

pub(crate) struct PairedDevices {
    path: PathBuf,
    devices: Mutex<Devices>,
}

impl PairedDevices {
    /// Reads the file. A missing one is an off link with no phones. One that
    /// cannot be read is too, with the reason: it is left alone until
    /// something here is changed.
    pub(crate) fn open(data_directory: &Path) -> (Self, Option<String>) {
        let path = data_directory.join(FILE_NAME);
        let (file, problem) = match read(&path) {
            Ok(file) => (file, None),
            Err(reason) => (
                None,
                Some(format!(
                    "The list of paired phones could not be read, so the phone link is off. \
                     Turning it on starts a new list. ({reason})"
                )),
            ),
        };
        let file = file.unwrap_or_else(|| LinkFile {
            enabled: false,
            mac_id: uuid::Uuid::new_v4().to_string(),
            devices: Vec::new(),
        });
        let signals = file
            .devices
            .iter()
            .map(|device| (device.id.clone(), CancellationToken::new()))
            .collect();
        let devices = Mutex::new(Devices { file, signals });
        (Self { path, devices }, problem)
    }

    pub(crate) fn enabled(&self) -> bool {
        self.lock().file.enabled
    }

    pub(crate) fn mac_id(&self) -> String {
        self.lock().file.mac_id.clone()
    }

    pub(crate) fn list(&self) -> Vec<PairedPhone> {
        self.lock()
            .file
            .devices
            .iter()
            .map(|device| PairedPhone {
                id: device.id.clone(),
                name: device.name.clone(),
                paired_at: device.paired_at.clone(),
                last_seen_at: device.last_seen_at.clone(),
            })
            .collect()
    }

    pub(crate) fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        self.change(|file| file.enabled = enabled).map(drop)
    }

    pub(crate) fn add(&self, name: &str, now: DateTime<Utc>) -> Result<NewPhone, String> {
        let mut secret = [0_u8; 32];
        rand::thread_rng().fill_bytes(&mut secret);
        let token = hex(&secret);
        let id = uuid::Uuid::new_v4().to_string();
        let device = Device {
            id: id.clone(),
            name: name.to_owned(),
            token_sha256: digest(&token),
            paired_at: moment(now),
            last_seen_at: None,
        };
        self.change(|file| file.devices.push(device))?
            .signals
            .insert(id.clone(), CancellationToken::new());
        Ok(NewPhone { id, token })
    }

    /// Forgets a phone and ends its streams. An unknown one is already gone.
    pub(crate) fn remove(&self, id: &str) -> Result<(), String> {
        let removed = self
            .change(|file| file.devices.retain(|device| device.id != id))?
            .signals
            .remove(id);
        if let Some(signal) = removed {
            signal.cancel();
        }
        Ok(())
    }

    /// The phone `token` belongs to, noting the visit at most once a minute.
    pub(crate) fn admit(&self, token: &str, now: DateTime<Utc>) -> Option<AdmittedPhone> {
        let presented = digest(token);
        let (id, due) = {
            let devices = self.lock();
            let device =
                devices.file.devices.iter().find(|device| {
                    same_bytes(device.token_sha256.as_bytes(), presented.as_bytes())
                })?;
            let due = device
                .last_seen_at
                .as_deref()
                .and_then(|seen| DateTime::parse_from_rfc3339(seen).ok())
                .is_none_or(|seen| now.signed_duration_since(seen) >= Duration::minutes(1));
            (device.id.clone(), due)
        };
        if due {
            let seen = self.change(|file| {
                for device in file.devices.iter_mut().filter(|device| device.id == id) {
                    device.last_seen_at = Some(moment(now));
                }
            });
            if let Err(error) = seen {
                eprintln!("Ticketry could not record a phone's visit: {error}");
            }
        }
        // Absent when the phone was removed meanwhile.
        let removed = self.lock().signals.get(&id).cloned()?;
        Some(AdmittedPhone { removed })
    }

    /// Writes a changed copy, then keeps it: a failed write changes nothing.
    fn change(&self, edit: impl FnOnce(&mut LinkFile)) -> Result<MutexGuard<'_, Devices>, String> {
        let mut devices = self.lock();
        let mut changed = devices.file.clone();
        edit(&mut changed);
        write(&self.path, &changed)
            .map_err(|error| format!("The list of paired phones could not be saved: {error}"))?;
        devices.file = changed;
        Ok(devices)
    }

    fn lock(&self) -> MutexGuard<'_, Devices> {
        self.devices.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read(path: &Path) -> Result<Option<LinkFile>, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn write(path: &Path, file: &LinkFile) -> std::io::Result<()> {
    let next = path.with_extension("json.next");
    // A leftover file would keep its own permissions.
    let _ = fs::remove_file(&next);
    let mut opened = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)?;
    opened.write_all(&serde_json::to_vec_pretty(file)?)?;
    opened.sync_all()?;
    fs::rename(&next, path)
}

fn digest(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn moment(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
#[path = "paired_devices_tests.rs"]
mod tests;

//! The one Mac this phone is paired with, and the sign-in it gave us.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::link_failure::LinkFailure;

const PAIRED_MAC_FILE: &str = "paired-mac.json";

/// Has no `Debug`, so the token cannot reach a log by accident.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairedMac {
    pub(crate) address: String,
    pub(crate) token: String,
    pub(crate) mac_id: String,
    pub(crate) mac_name: String,
}

/// What the page may know: everything except the token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairedMacView {
    pub(crate) address: String,
    pub(crate) mac_id: String,
    pub(crate) mac_name: String,
}

impl PairedMac {
    pub(crate) fn view(&self) -> PairedMacView {
        PairedMacView {
            address: self.address.clone(),
            mac_id: self.mac_id.clone(),
            mac_name: self.mac_name.clone(),
        }
    }
}

pub(crate) struct PairedMacStore {
    file: PathBuf,
    current: Mutex<Option<PairedMac>>,
}

impl PairedMacStore {
    /// An unreadable file counts as unpaired: pairing again replaces it.
    pub(crate) fn open(data_directory: &Path) -> Self {
        let file = data_directory.join(PAIRED_MAC_FILE);
        let current = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            file,
            current: Mutex::new(current),
        }
    }

    pub(crate) fn current(&self) -> Option<PairedMac> {
        self.lock().clone()
    }

    pub(crate) fn save(&self, mac: PairedMac) -> Result<(), LinkFailure> {
        let mut current = self.lock();
        self.write(&mac).map_err(|_| {
            LinkFailure::refused("storage_failed", "This phone could not save its sign-in.")
        })?;
        *current = Some(mac);
        Ok(())
    }

    pub(crate) fn forget(&self) -> Result<(), LinkFailure> {
        let mut current = self.lock();
        match fs::remove_file(&self.file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(
                LinkFailure::refused("storage_failed", "This phone could not delete its sign-in."),
            ),
            _ => {
                *current = None;
                Ok(())
            }
        }
    }

    /// Writes beside the file and renames over it, so a crash cannot leave
    /// half a sign-in behind.
    fn write(&self, mac: &PairedMac) -> std::io::Result<()> {
        if let Some(directory) = self.file.parent() {
            fs::create_dir_all(directory)?;
        }
        let staged = self.file.with_extension("json.new");
        // A leftover file would keep its own permissions.
        let _ = fs::remove_file(&staged);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&staged)?;
        file.write_all(&serde_json::to_vec(mac)?)?;
        file.sync_all()?;
        fs::rename(&staged, &self.file)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<PairedMac>> {
        self.current
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac() -> PairedMac {
        PairedMac {
            address: "http://127.0.0.1:45210".into(),
            token: "invented-token".into(),
            mac_id: "mac-1".into(),
            mac_name: "Desk Mac".into(),
        }
    }

    #[test]
    fn the_sign_in_survives_a_restart_and_leaves_no_trace_once_forgotten() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("not-made-yet");
        let store = PairedMacStore::open(&data);
        assert!(store.current().is_none());
        store.save(mac()).unwrap();

        let reopened = PairedMacStore::open(&data);
        assert_eq!(reopened.current().unwrap().token, "invented-token");
        reopened.forget().unwrap();
        reopened.forget().unwrap();
        assert!(reopened.current().is_none());
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_sign_in() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join(PAIRED_MAC_FILE);
        fs::write(&file, "{ not json").unwrap();
        let store = PairedMacStore::open(directory.path());
        assert!(store.current().is_none());
        store.save(mac()).unwrap();
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn the_page_never_sees_the_token() {
        let shown = serde_json::to_string(&mac().view()).unwrap();
        assert_eq!(
            shown,
            r#"{"address":"http://127.0.0.1:45210","macId":"mac-1","macName":"Desk Mac"}"#
        );
    }
}

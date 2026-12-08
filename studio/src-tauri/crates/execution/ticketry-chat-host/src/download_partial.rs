//! The resumable partial of a release download and its metadata (D-35, D-45).
//!
//! `downloads/<asset>.partial` holds the bytes received so far and
//! `<asset>.partial.json` names the asset and the length at the last fsync.
//! Only synced bytes are trusted: opening the partial truncates anything
//! written after the last fsync.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::archive_download::DownloadFailure;
use crate::release_pin::ReleaseAsset;

/// The partial's metadata: which asset it holds and how much is durable.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PartialRecord {
    pub(crate) url: String,
    pub(crate) bytes: u64,
    pub(crate) sha256: String,
    pub(crate) synced_bytes: u64,
}

/// The files a download of one asset keeps in `downloads/`.
#[derive(Clone, Debug)]
pub(crate) struct PartialPaths {
    pub(crate) partial: PathBuf,
    pub(crate) record: PathBuf,
}

impl PartialPaths {
    pub(crate) fn new(downloads: &Path, asset: &ReleaseAsset) -> Self {
        Self {
            partial: downloads.join(format!("{}.partial", asset.name)),
            record: downloads.join(format!("{}.partial.json", asset.name)),
        }
    }

    /// The durable bytes of a partial of exactly this asset, if any.
    pub(crate) fn synced_bytes(&self, asset: &ReleaseAsset) -> u64 {
        let record = fs::read(&self.record).ok().and_then(|b| serde_json::from_slice::<PartialRecord>(&b).ok());
        match record {
            Some(r) if r.url == asset.url && r.bytes == asset.bytes && r.sha256 == asset.sha256 => {
                let on_disk = fs::metadata(&self.partial).map(|m| m.len()).unwrap_or(0);
                r.synced_bytes.min(on_disk).min(asset.bytes)
            }
            _ => 0,
        }
    }

    pub(crate) fn write_record(&self, asset: &ReleaseAsset, synced_bytes: u64) -> io::Result<()> {
        let record = PartialRecord {
            url: asset.url.clone(),
            bytes: asset.bytes,
            sha256: asset.sha256.clone(),
            synced_bytes,
        };
        let temporary = self.record.with_extension("json.tmp");
        let mut file = File::create(&temporary)?;
        file.write_all(&serde_json::to_vec(&record).map_err(io::Error::other)?)?;
        file.sync_all()?;
        fs::rename(&temporary, &self.record)
    }

    pub(crate) fn remove(&self) {
        let _ = fs::remove_file(&self.partial);
        let _ = fs::remove_file(&self.record);
    }
}

/// The partial file, its length, and when it was last made durable.
pub(crate) struct PartialWriter {
    paths: PartialPaths,
    asset: ReleaseAsset,
    file: File,
    pub(crate) length: u64,
    synced: u64,
    sync_every: u64,
}

impl PartialWriter {
    /// Opens the partial and drops any bytes written after the last fsync.
    pub(crate) fn open(paths: &PartialPaths, asset: &ReleaseAsset, synced: u64, sync_every: u64) -> Result<Self, DownloadFailure> {
        let io = |e: io::Error| DownloadFailure::from_io(&e);
        let file = OpenOptions::new().create(true).append(true).open(&paths.partial).map_err(io)?;
        file.set_len(synced).map_err(io)?;
        file.sync_all().map_err(io)?;
        paths.write_record(asset, synced).map_err(io)?;
        Ok(Self { paths: paths.clone(), asset: asset.clone(), file, length: synced, synced, sync_every })
    }

    pub(crate) fn append(&mut self, bytes: &[u8]) -> Result<(), DownloadFailure> {
        if self.length + bytes.len() as u64 > self.asset.bytes {
            self.paths.remove();
            return Err(DownloadFailure::SizeMismatch);
        }
        self.file.write_all(bytes).map_err(|e| DownloadFailure::from_io(&e))?;
        self.length += bytes.len() as u64;
        if self.length - self.synced >= self.sync_every {
            self.sync()?;
        }
        Ok(())
    }

    pub(crate) fn truncate_to(&mut self, length: u64) -> Result<(), DownloadFailure> {
        self.file.set_len(length).map_err(|e| DownloadFailure::from_io(&e))?;
        self.length = length;
        self.synced = self.synced.min(length);
        self.sync()
    }

    pub(crate) fn restart(&mut self) -> Result<(), DownloadFailure> {
        self.truncate_to(0)
    }

    pub(crate) fn sync(&mut self) -> Result<(), DownloadFailure> {
        let io = |e: io::Error| DownloadFailure::from_io(&e);
        self.file.sync_data().map_err(io)?;
        self.synced = self.length;
        self.paths.write_record(&self.asset, self.synced).map_err(io)
    }

    pub(crate) fn cancel(&mut self) -> DownloadFailure {
        match self.sync() {
            Ok(()) => DownloadFailure::Cancelled { partial_bytes: self.synced },
            Err(failure) => failure,
        }
    }
}

//! Install from a file: a chosen archive is copied, never moved or changed (D-42).
//!
//! The chosen file is read once into `downloads/<asset>.import` while its size
//! is capped at the pinned size, then verified exactly as a download is. A
//! paused download's partial and its metadata are never touched; a file that
//! is not the pinned archive fails `wrongFile` and only the import is deleted.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::archive_download::DownloadFailure;
use crate::archive_unpack::{ArchiveCheck, VerifiedArchive};
use crate::release_pin::ReleaseAsset;

const COPY_CHUNK: usize = 1 << 20;

/// Where an imported copy of the asset is kept while it is checked.
pub(crate) fn import_path(downloads: &Path, asset: &ReleaseAsset) -> PathBuf {
    downloads.join(format!("{}.import", asset.name))
}

/// Copies `chosen` into `downloads/` and returns it verified. Blocking.
pub(crate) fn import_archive_file(
    chosen: &Path,
    asset: &ReleaseAsset,
    downloads: &Path,
) -> Result<VerifiedArchive, DownloadFailure> {
    fs::create_dir_all(downloads).map_err(|e| DownloadFailure::from_io(&e))?;
    let destination = import_path(downloads, asset);
    let outcome = copy_capped(chosen, &destination, asset.bytes).and_then(|()| {
        match VerifiedArchive::check(&destination, asset.bytes, &asset.sha256) {
            Ok(archive) => Ok(archive),
            Err(ArchiveCheck::Io(error)) => Err(DownloadFailure::from_io(&error)),
            Err(ArchiveCheck::Size | ArchiveCheck::Checksum) => Err(DownloadFailure::WrongFile),
        }
    });
    if outcome.is_err() {
        let _ = fs::remove_file(&destination);
    }
    outcome
}

fn copy_capped(chosen: &Path, destination: &Path, limit: u64) -> Result<(), DownloadFailure> {
    let mut source = File::open(chosen).map_err(|_| DownloadFailure::WrongFile)?;
    if !source.metadata().map_err(|_| DownloadFailure::WrongFile)?.is_file() {
        return Err(DownloadFailure::WrongFile);
    }
    let write = |e: io::Error| DownloadFailure::from_io(&e);
    let mut output = OpenOptions::new().write(true).create(true).truncate(true).open(destination).map_err(write)?;
    let mut buffer = vec![0; COPY_CHUNK];
    let mut copied = 0u64;
    loop {
        let read = source.read(&mut buffer).map_err(|_| DownloadFailure::WrongFile)?;
        if read == 0 {
            break;
        }
        copied += read as u64;
        if copied > limit {
            return Err(DownloadFailure::WrongFile);
        }
        output.write_all(&buffer[..read]).map_err(write)?;
    }
    output.sync_all().map_err(write)
}

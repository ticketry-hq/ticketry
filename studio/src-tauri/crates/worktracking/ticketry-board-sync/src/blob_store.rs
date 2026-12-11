//! Verified, content-addressed files shared by attachments and documents.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use sha2::{Digest, Sha256};

pub const MAX_BOARD_FILE_BYTES: u64 = 50 * 1_000_000;
const BLOB_DIRECTORY: &str = "board-blobs";

#[derive(Clone, Debug)]
pub struct BoardBlobStore {
    root: PathBuf,
    verified: Arc<Mutex<HashMap<String, BlobStamp>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BlobStamp {
    length: u64,
    modified: SystemTime,
    #[cfg(unix)]
    inode: u64,
}

impl BlobStamp {
    fn of(file: &File) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata()?;
        Ok(Self {
            length: meta.len(),
            modified: meta.modified()?,
            #[cfg(unix)]
            inode: meta.ino(),
        })
    }
}

impl BoardBlobStore {
    pub fn new(data_directory: &Path) -> Self {
        Self::under_media(&data_directory.join("media"))
    }

    pub fn under_media(media: &Path) -> Self {
        Self {
            root: media.join(BLOB_DIRECTORY),
            verified: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn media_path(digest: &str) -> String {
        format!("{BLOB_DIRECTORY}/{digest}")
    }

    /// Stage and verify a blob before publishing its canonical name. Identical
    /// content converges on one path even if two writers stage it concurrently.
    pub fn store(&self, bytes: &[u8]) -> io::Result<String> {
        let digest = hex_digest(Sha256::new_with_prefix(bytes));
        if self.open_verified(&digest).is_err() {
            self.receive(&digest, bytes.len() as u64, bytes)?;
        }
        Ok(digest)
    }

    pub fn read(&self, digest: &str) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.open(digest)?
            .take(MAX_BOARD_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BOARD_FILE_BYTES
            || hex_digest(Sha256::new_with_prefix(&bytes)) != digest
        {
            return Err(invalid_blob());
        }
        Ok(bytes)
    }

    pub(crate) fn open(&self, digest: &str) -> io::Result<File> {
        let path = self.path(digest)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.len() > MAX_BOARD_FILE_BYTES {
            return Err(invalid_blob());
        }
        File::open(path)
    }

    pub(crate) fn open_verified(&self, digest: &str) -> io::Result<File> {
        let mut file = self.open(digest)?;
        let stamp = BlobStamp::of(&file)?;
        if self
            .verified
            .lock()
            .ok()
            .and_then(|rows| rows.get(digest).copied())
            == Some(stamp)
        {
            return Ok(file);
        }
        let mut hash = Sha256::new();
        let count = io::copy(&mut (&mut file).take(MAX_BOARD_FILE_BYTES + 1), &mut hash)?;
        if count > MAX_BOARD_FILE_BYTES
            || hex_digest(hash) != digest
            || BlobStamp::of(&file)? != stamp
        {
            return Err(invalid_blob());
        }
        if let Ok(mut rows) = self.verified.lock() {
            rows.insert(digest.to_owned(), stamp);
        }
        file.rewind()?;
        Ok(file)
    }

    pub(crate) fn receive(
        &self,
        digest: &str,
        length: u64,
        mut source: impl Read,
    ) -> io::Result<()> {
        let target = self.path(digest)?;
        if length > MAX_BOARD_FILE_BYTES {
            return Err(invalid_blob());
        }
        fs::create_dir_all(&self.root)?;
        let temporary = self
            .root
            .join(format!(".receive-{}", uuid::Uuid::new_v4().simple()));
        let result = stage_verified(&temporary, digest, length, &mut source)
            .and_then(|()| fs::rename(&temporary, target))
            .and_then(|()| File::open(&self.root)?.sync_all());
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }

    pub(crate) fn expire(&self, digest: &str) -> io::Result<()> {
        let path = self.path(digest)?;
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn path(&self, digest: &str) -> io::Result<PathBuf> {
        if !valid_digest(digest) {
            return Err(invalid_blob());
        }
        Ok(self.root.join(digest))
    }
}

/// The name a blob is stored and requested by: lowercase hex SHA-256.
fn hex_digest(hash: Sha256) -> String {
    format!("{:x}", hash.finalize())
}

pub(crate) fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn stage_verified(
    path: &Path,
    digest: &str,
    length: u64,
    source: &mut impl Read,
) -> io::Result<()> {
    let mut output = OpenOptions::new().create_new(true).write(true).open(path)?;
    let mut remaining = length;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    while remaining > 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        source.read_exact(&mut buffer[..count])?;
        hash.update(&buffer[..count]);
        output.write_all(&buffer[..count])?;
        remaining -= count as u64;
    }
    if hex_digest(hash) != digest {
        return Err(invalid_blob());
    }
    output.sync_all()
}

fn invalid_blob() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid board file digest or size",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_content_has_one_object_and_bad_bytes_never_publish() {
        let directory = tempfile::tempdir().unwrap();
        let store = BoardBlobStore::new(directory.path());
        let first = store.store(b"same content").unwrap();
        assert_eq!(store.store(b"same content").unwrap(), first);
        assert_eq!(store.read(&first).unwrap(), b"same content");
        let new_digest = hex_digest(Sha256::new_with_prefix(b"digest input"));
        assert!(store
            .receive(&new_digest, 12, &b"tampered txt"[..])
            .is_err());
        assert!(store.open(&new_digest).is_err());
        assert!(store.open("../../outside").is_err());
        assert_eq!(fs::read_dir(&store.root).unwrap().count(), 1);
    }
}

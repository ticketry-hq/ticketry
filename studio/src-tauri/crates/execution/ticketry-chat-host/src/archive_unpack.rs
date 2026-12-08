//! Unpacks a verified T3 release archive under Ticketry's own entry policy (D-36).
//!
//! The archive's sha256 is checked over the whole file before it is opened as
//! a tar ([`VerifiedArchive`]). Entries are then read by hand from a gzip
//! stream: only regular files and folders under the pinned root, with normal
//! path components, are accepted; links, devices and every other type are
//! refused, and `Archive::unpack` is never used, so no archive mode, mtime or
//! extended attribute reaches the disk. Files are created with `create_new`
//! and hashed while written, within the pin's file and byte counts. Modes are
//! then finalised bottom-up to read-only values, and the finished tree is
//! listed with [`list_installed_tree`], the function the launch check uses,
//! so one listing defines the digest at unpack, inspection and launch (D-33).

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar::EntryType;

use crate::release_pin::ReleaseTree;
use crate::tree_digest::{hash_file, hex, list_installed_tree, EntryKind, TreeEntry, TreeListing, MODE_MASK};

const MAX_PATH_BYTES: usize = 1024;
const COPY_CHUNK: usize = 1 << 16;
const FOLDER_MODE: u32 = 0o555;

/// An archive whose size and sha256 were checked against the pin; the only
/// way into [`unpack_verified_archive`].
#[derive(Debug)]
pub(crate) struct VerifiedArchive {
    path: PathBuf,
}

/// Why a file is not the pinned archive.
#[derive(Debug)]
pub(crate) enum ArchiveCheck {
    Size,
    Checksum,
    Io(io::Error),
}

impl VerifiedArchive {
    /// Hashes the whole file and admits it only at the pinned size and sha256.
    pub(crate) fn check(path: &Path, bytes: u64, sha256: &str) -> Result<Self, ArchiveCheck> {
        if fs::metadata(path).map_err(ArchiveCheck::Io)?.len() != bytes {
            return Err(ArchiveCheck::Size);
        }
        let digest = hash_file(path).map_err(ArchiveCheck::Io)?;
        if hex(&digest) != sha256 {
            return Err(ArchiveCheck::Checksum);
        }
        Ok(Self { path: path.to_owned() })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

/// How far unpacking has got, by file count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnpackProgress {
    pub(crate) files: u64,
    pub(crate) total_files: u64,
}

/// Why an archive was not unpacked.
#[derive(Debug)]
pub(crate) enum UnpackRefusal {
    /// An entry broke the policy (`extractRefused`).
    Refused { path: String, why: &'static str },
    /// The entries were allowed but are not the pinned tree (`treeMismatch`).
    TreeMismatch,
    /// Writing to the staging folder failed (`diskFull` or `writeFailed`).
    Write(io::Error),
}

impl UnpackRefusal {
    fn refused(path: &str, why: &'static str) -> Self {
        Self::Refused { path: path.to_owned(), why }
    }
}

/// Unpacks `archive` into `staging` and returns the finished tree's listing,
/// which equals the pinned tree. On any refusal the caller deletes `staging`.
pub(crate) fn unpack_verified_archive(
    archive: &VerifiedArchive,
    staging: &Path,
    tree: &ReleaseTree,
    progress: impl FnMut(UnpackProgress),
) -> Result<TreeListing, UnpackRefusal> {
    let listing = unpack_and_list(archive, staging, tree, progress)?;
    listing.compare_with_pin(tree).map_err(|_| UnpackRefusal::TreeMismatch)?;
    Ok(listing)
}

/// Writes the admitted entries into `staging`, finalises their modes and
/// lists the result as the launch check will.
fn unpack_and_list(
    archive: &VerifiedArchive,
    staging: &Path,
    tree: &ReleaseTree,
    progress: impl FnMut(UnpackProgress),
) -> Result<TreeListing, UnpackRefusal> {
    let written = write_entries(archive, staging, tree, progress)?;
    finalise_modes(staging, &written).map_err(UnpackRefusal::Write)?;
    list_installed_tree(staging).map_err(|_| UnpackRefusal::TreeMismatch)
}

/// The entry policy and the pin's counts, applied while each admitted entry
/// is written. Returns what the headers said, for the file modes.
fn write_entries(
    archive: &VerifiedArchive,
    staging: &Path,
    tree: &ReleaseTree,
    mut progress: impl FnMut(UnpackProgress),
) -> Result<TreeListing, UnpackRefusal> {
    let file = File::open(archive.path()).map_err(UnpackRefusal::Write)?;
    let mut tar = tar::Archive::new(GzDecoder::new(BufReader::new(file)));
    let unreadable = |_| UnpackRefusal::refused("", "the archive could not be read");
    let mut listing = TreeListing::default();
    for entry in tar.entries().map_err(unreadable)? {
        let mut entry = entry.map_err(unreadable)?;
        let Some(path) = admitted_path(&entry.path_bytes(), &tree.root, entry.header().entry_type())?
        else {
            continue;
        };
        let mode = entry.header().mode().map_err(|_| UnpackRefusal::refused(&path, "bad mode"))?;
        let added = match entry.header().entry_type() {
            EntryType::Directory => {
                make_folder(&staging.join(&path))?;
                listing.insert(TreeEntry { kind: EntryKind::Dir, mode, size: 0, sha256: [0; 32], path: path.clone() })
            }
            _ => {
                let size = entry.header().size().map_err(|_| UnpackRefusal::refused(&path, "bad size"))?;
                if listing.get(&path).is_some() {
                    return Err(UnpackRefusal::refused(&path, "duplicate entry"));
                }
                if listing.bytes().saturating_add(size) > tree.bytes || listing.files() >= tree.files {
                    return Err(UnpackRefusal::TreeMismatch);
                }
                let sha256 = copy_entry(&mut entry, staging, &path, size)?;
                let added = listing.insert(TreeEntry { kind: EntryKind::File, mode, size, sha256, path: path.clone() });
                progress(UnpackProgress { files: listing.files(), total_files: tree.files });
                added
            }
        };
        if !added {
            return Err(UnpackRefusal::refused(&path, "duplicate entry"));
        }
    }
    Ok(listing)
}

/// The entry's path below the root, `None` for the root folder itself, or a
/// refusal when the entry breaks the policy.
fn admitted_path(raw: &[u8], root: &str, kind: EntryType) -> Result<Option<String>, UnpackRefusal> {
    let shown = String::from_utf8_lossy(raw).into_owned();
    if !matches!(kind, EntryType::Regular | EntryType::Directory) {
        return Err(UnpackRefusal::refused(&shown, "not a regular file or folder"));
    }
    if raw.len() > MAX_PATH_BYTES {
        return Err(UnpackRefusal::refused(&shown, "path too long"));
    }
    if raw.contains(&0) || raw.contains(&b'\n') {
        return Err(UnpackRefusal::refused(&shown, "NUL or newline in path"));
    }
    let text = std::str::from_utf8(raw).map_err(|_| UnpackRefusal::refused(&shown, "path is not UTF-8"))?;
    let text = if kind == EntryType::Directory { text.strip_suffix('/').unwrap_or(text) } else { text };
    let mut parts = text.split('/');
    if parts.next() != Some(root) {
        return Err(UnpackRefusal::refused(&shown, "outside the pinned root"));
    }
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        return if kind == EntryType::Directory {
            Ok(None)
        } else {
            Err(UnpackRefusal::refused(&shown, "the root is not a folder"))
        };
    }
    for part in &rest {
        if part.is_empty() || *part == "." || *part == ".." {
            return Err(UnpackRefusal::refused(&shown, "not a normal path component"));
        }
        if part.starts_with("._") {
            return Err(UnpackRefusal::refused(&shown, "AppleDouble file"));
        }
    }
    Ok(Some(rest.join("/")))
}

fn make_folder(path: &Path) -> Result<(), UnpackRefusal> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(UnpackRefusal::refused(&path.display().to_string(), "duplicate entry")),
        Err(_) => fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
            .map_err(UnpackRefusal::Write),
    }
}

/// Copies one file entry while hashing it; the bytes must equal the header size.
fn copy_entry(
    entry: &mut impl Read,
    staging: &Path,
    path: &str,
    size: u64,
) -> Result<[u8; 32], UnpackRefusal> {
    let destination = staging.join(path);
    if let Some(parent) = destination.parent() {
        make_folder(parent)?;
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&destination)
        .map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => UnpackRefusal::refused(path, "duplicate entry"),
            _ => UnpackRefusal::Write(e),
        })?;
    let mut hasher = Sha256::new();
    let mut written = 0u64;
    let mut buffer = vec![0; COPY_CHUNK];
    loop {
        let read = entry
            .read(&mut buffer)
            .map_err(|_| UnpackRefusal::refused(path, "the archive could not be read"))?;
        if read == 0 {
            break;
        }
        written += read as u64;
        if written > size {
            return Err(UnpackRefusal::refused(path, "more bytes than the header size"));
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read]).map_err(UnpackRefusal::Write)?;
    }
    if written != size {
        return Err(UnpackRefusal::refused(path, "fewer bytes than the header size"));
    }
    Ok(hasher.finalize().into())
}

/// Sets every file to its header mode masked with 0o555, then every folder
/// on disk, whether it had an entry or was made for a file, to 0555, deepest
/// first, so nothing is locked before its children are done.
fn finalise_modes(staging: &Path, listing: &TreeListing) -> io::Result<()> {
    for entry in listing.entries().filter(|entry| entry.kind == EntryKind::File) {
        fs::set_permissions(staging.join(&entry.path), fs::Permissions::from_mode(entry.mode & MODE_MASK))?;
    }
    lock_folders(staging)
}

/// Every folder below `dir` to [`FOLDER_MODE`], children before parents.
fn lock_folders(dir: &Path) -> io::Result<()> {
    for child in fs::read_dir(dir)? {
        let child = child?;
        if child.file_type()?.is_dir() {
            lock_folders(&child.path())?;
            fs::set_permissions(child.path(), fs::Permissions::from_mode(FOLDER_MODE))?;
        }
    }
    Ok(())
}

/// An archive's pin facts, computed with the installer's own entry policy
/// and digest: `(bytes, sha256, tree listing)`. The tree is unpacked into a
/// folder beside the archive, listed as the launch check lists it, and
/// deleted. For the pin-upgrade inspector (D-49); any refused entry is an error.
pub fn inspect_release_archive(path: &Path, root: &str) -> Result<(u64, String, TreeListing), String> {
    let bytes = fs::metadata(path).map_err(|e| e.to_string())?.len();
    let sha256 = hex(&hash_file(path).map_err(|e| e.to_string())?);
    let archive = VerifiedArchive::check(path, bytes, &sha256).map_err(|e| format!("{e:?}"))?;
    let unbounded = ReleaseTree {
        root: root.to_owned(),
        files: u64::MAX,
        directories: u64::MAX,
        bytes: u64::MAX,
        digest: String::new(),
        executable: String::new(),
        executable_sha256: String::new(),
    };
    let name = path.file_name().ok_or("the archive path has no file name")?.to_string_lossy();
    let staging = path.with_file_name(format!("{name}.inspect-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&staging).map_err(|e| e.to_string())?;
    let listed = unpack_and_list(&archive, &staging, &unbounded, |_| {});
    let removed = remove_tree(&staging);
    let listing = listed.map_err(|refusal| format!("{refusal:?}"))?;
    removed.map_err(|e| e.to_string())?;
    Ok((bytes, sha256, listing))
}

/// Makes a staged or installed tree writable again so it can be deleted.
pub(crate) fn make_tree_writable(root: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(root)?;
    if !meta.is_dir() {
        return Ok(());
    }
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    for child in fs::read_dir(root)? {
        let child = child?;
        let meta = fs::symlink_metadata(child.path())?;
        if meta.is_dir() {
            make_tree_writable(&child.path())?;
        } else if meta.is_file() {
            fs::set_permissions(child.path(), fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(())
}

/// Deletes a tree the installer made, read-only folders included.
pub(crate) fn remove_tree(root: &Path) -> io::Result<()> {
    match make_tree_writable(root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    }
    fs::remove_dir_all(root)
}

#[cfg(test)]
#[path = "archive_unpack_tests.rs"]
mod tests;

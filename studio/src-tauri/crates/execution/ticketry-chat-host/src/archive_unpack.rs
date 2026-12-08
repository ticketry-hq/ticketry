//! Unpacks a verified T3 release archive under Ticketry's own entry policy (D-36).
//!
//! The archive's sha256 is checked over the whole file before it is opened as
//! a tar ([`VerifiedArchive`]). Entries are then read by hand from a gzip
//! stream: only regular files and folders under the pinned root, with normal
//! path components, are accepted; links, devices and every other type are
//! refused, and `Archive::unpack` is never used, so no archive mode, mtime or
//! extended attribute reaches the disk. Files are created with `create_new`
//! and hashed while written. The finished listing must equal the pin before
//! modes are finalised bottom-up to the read-only values the digest assumes.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar::EntryType;

use crate::release_pin::ReleaseTree;
use crate::tree_digest::{hash_file, hex, EntryKind, TreeEntry, TreeListing, MODE_MASK};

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

/// Where unpacked bytes go: a staging folder, or nowhere (hash only).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnpackTarget<'a> {
    Staging(&'a Path),
    /// Hash and compare with the pin, writing nothing (tests).
    #[cfg(test)]
    InspectOnly,
    /// Hash only, with no pinned tree to compare: the pin-upgrade inspector.
    Survey,
}

/// Unpacks `archive` into `target` and returns the listing it wrote, which
/// equals the pinned tree. On any refusal the caller deletes the staging folder.
pub(crate) fn unpack_verified_archive(
    archive: &VerifiedArchive,
    target: UnpackTarget<'_>,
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
                if let UnpackTarget::Staging(staging) = target {
                    make_folder(&staging.join(&path))?;
                }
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
                let sha256 = copy_entry(&mut entry, target, &path, size)?;
                let added = listing.insert(TreeEntry { kind: EntryKind::File, mode, size, sha256, path: path.clone() });
                progress(UnpackProgress { files: listing.files(), total_files: tree.files });
                added
            }
        };
        if !added {
            return Err(UnpackRefusal::refused(&path, "duplicate entry"));
        }
    }
    if target != UnpackTarget::Survey {
        listing.compare_with_pin(tree).map_err(|_| UnpackRefusal::TreeMismatch)?;
    }
    if let UnpackTarget::Staging(staging) = target {
        finalise_modes(staging, &listing).map_err(UnpackRefusal::Write)?;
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
    target: UnpackTarget<'_>,
    path: &str,
    size: u64,
) -> Result<[u8; 32], UnpackRefusal> {
    let mut output = match target {
        UnpackTarget::Staging(staging) => {
            let destination = staging.join(path);
            if let Some(parent) = destination.parent() {
                make_folder(parent)?;
            }
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&destination)
                .map_err(|e| match e.kind() {
                    io::ErrorKind::AlreadyExists => UnpackRefusal::refused(path, "duplicate entry"),
                    _ => UnpackRefusal::Write(e),
                })?;
            Some(file)
        }
        _ => None,
    };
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
        if let Some(file) = output.as_mut() {
            file.write_all(&buffer[..read]).map_err(UnpackRefusal::Write)?;
        }
    }
    if written != size {
        return Err(UnpackRefusal::refused(path, "fewer bytes than the header size"));
    }
    Ok(hasher.finalize().into())
}

/// Sets every file to its header mode masked with 0o555 and every folder to
/// 0555, deepest first, so nothing is locked before its children are done.
fn finalise_modes(staging: &Path, listing: &TreeListing) -> io::Result<()> {
    let mut entries: Vec<&TreeEntry> = listing.entries().collect();
    entries.sort_by_key(|e| (e.kind == EntryKind::Dir, std::cmp::Reverse(e.path.matches('/').count())));
    for entry in entries {
        let mode = match entry.kind {
            EntryKind::File => entry.mode & MODE_MASK,
            EntryKind::Dir => FOLDER_MODE,
        };
        fs::set_permissions(staging.join(&entry.path), fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

/// An archive's pin facts, computed with the installer's own entry policy
/// and digest: `(bytes, sha256, tree listing)`. Writes nothing. For the
/// pin-upgrade inspector (D-49); any refused entry is an error.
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
    let listing = unpack_verified_archive(&archive, UnpackTarget::Survey, &unbounded, |_| {})
        .map_err(|refusal| format!("{refusal:?}"))?;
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

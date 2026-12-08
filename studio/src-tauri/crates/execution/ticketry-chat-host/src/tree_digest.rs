//! The canonical tree digest of an unpacked T3 release (D-33).
//!
//! One line per entry below the root, the root itself excluded: a file is
//! `f <mode> <size> <sha256> <path>\n`, a folder `d <mode> 0 - <path>\n`. The
//! mode is masked with 0o555 and printed as four octal digits; the path is
//! relative and `/`-separated. Lines are sorted by path bytes and the digest is
//! the lowercase hex sha256 of their concatenation. The unpacker builds a
//! listing from header modes while writing; [`verify_installed_tree`] builds
//! one by re-reading an installed folder. Both give the same digest because
//! the installer sets every mode to exactly the masked value.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::release_pin::ReleaseTree;

/// The permission bits a tree digest keeps.
pub(crate) const MODE_MASK: u32 = 0o555;
const READ_CHUNK: usize = 1 << 20;

/// What one entry of the tree is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    File,
    Dir,
}

/// One file or folder below the release root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TreeEntry {
    pub(crate) kind: EntryKind,
    pub(crate) mode: u32,
    pub(crate) size: u64,
    pub(crate) sha256: [u8; 32],
    pub(crate) path: String,
}

impl TreeEntry {
    fn line(&self) -> String {
        match self.kind {
            EntryKind::File => format!(
                "f {:04o} {} {} {}\n",
                self.mode & MODE_MASK,
                self.size,
                hex(&self.sha256),
                self.path
            ),
            EntryKind::Dir => format!("d {:04o} 0 - {}\n", self.mode & MODE_MASK, self.path),
        }
    }
}

/// Every entry of a tree, keyed by path so the order is by path bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeListing {
    entries: BTreeMap<String, TreeEntry>,
}

impl TreeListing {
    /// Adds an entry; `false` when its path is already listed.
    pub(crate) fn insert(&mut self, entry: TreeEntry) -> bool {
        if self.entries.contains_key(&entry.path) {
            return false;
        }
        self.entries.insert(entry.path.clone(), entry);
        true
    }

    pub(crate) fn get(&self, path: &str) -> Option<&TreeEntry> {
        self.entries.get(path)
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = &TreeEntry> {
        self.entries.values()
    }

    /// The number of regular files.
    pub fn files(&self) -> u64 {
        self.count(EntryKind::File)
    }

    /// The number of folders below the root.
    pub fn directories(&self) -> u64 {
        self.count(EntryKind::Dir)
    }

    /// The total bytes of every regular file.
    pub fn bytes(&self) -> u64 {
        self.entries().filter(|e| e.kind == EntryKind::File).map(|e| e.size).sum()
    }

    /// The lowercase hex sha256 of the file at `path`, when it is listed.
    pub fn file_sha256(&self, path: &str) -> Option<String> {
        self.get(path).filter(|e| e.kind == EntryKind::File).map(|e| hex(&e.sha256))
    }

    /// The D-33 digest of the whole listing.
    pub fn digest(&self) -> String {
        let mut hasher = Sha256::new();
        for entry in self.entries.values() {
            hasher.update(entry.line().as_bytes());
        }
        hex(&hasher.finalize().into())
    }

    fn count(&self, kind: EntryKind) -> u64 {
        self.entries().filter(|e| e.kind == kind).count() as u64
    }

    /// The first way this listing differs from the pinned tree, if any.
    pub(crate) fn compare_with_pin(&self, tree: &ReleaseTree) -> Result<(), TreeMismatch> {
        let differs = |what| Err(TreeMismatch { path: String::new(), what });
        if self.files() != tree.files || self.directories() != tree.directories {
            return differs(MismatchKind::Count);
        }
        if self.bytes() != tree.bytes {
            return differs(MismatchKind::Size);
        }
        if self.file_sha256(&tree.executable).as_deref() != Some(tree.executable_sha256.as_str()) {
            return Err(TreeMismatch { path: tree.executable.clone(), what: MismatchKind::Hash });
        }
        if self.digest() != tree.digest {
            return differs(MismatchKind::Digest);
        }
        Ok(())
    }
}

/// What differed between a tree and the pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MismatchKind {
    Missing,
    Extra,
    Type,
    Size,
    Hash,
    Count,
    Digest,
    Unreadable,
}

/// The first difference found; `path` is empty when no one entry is to blame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TreeMismatch {
    pub(crate) path: String,
    pub(crate) what: MismatchKind,
}

impl fmt::Display for TreeMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "installed tree differs from the pin ({:?})", self.what)?;
        if !self.path.is_empty() {
            write!(f, " at {}", self.path)?;
        }
        Ok(())
    }
}

/// Re-reads an installed folder and compares it with the pinned tree: the
/// same entry set, sizes, masked modes, executable hash and digest. Links and
/// other entry types are mismatches; nothing is followed. Blocking: run it on
/// a blocking thread.
pub(crate) fn verify_installed_tree(root: &Path, tree: &ReleaseTree) -> Result<(), TreeMismatch> {
    let listing = list_installed_tree(root)?;
    listing.compare_with_pin(tree)
}

/// Lists an installed folder without following links.
pub(crate) fn list_installed_tree(root: &Path) -> Result<TreeListing, TreeMismatch> {
    let mut listing = TreeListing::default();
    let meta = fs::symlink_metadata(root).map_err(|_| mismatch("", MismatchKind::Missing))?;
    if !meta.is_dir() {
        return Err(mismatch("", MismatchKind::Type));
    }
    walk(root, "", &mut listing)?;
    Ok(listing)
}

fn walk(dir: &Path, prefix: &str, listing: &mut TreeListing) -> Result<(), TreeMismatch> {
    let unreadable = |_| mismatch(prefix, MismatchKind::Unreadable);
    let mut children = Vec::new();
    for entry in fs::read_dir(dir).map_err(unreadable)? {
        children.push(entry.map_err(unreadable)?);
    }
    for child in children {
        let name = child.file_name().into_string().map_err(|_| mismatch(prefix, MismatchKind::Extra))?;
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let meta = fs::symlink_metadata(child.path()).map_err(|_| mismatch(&path, MismatchKind::Unreadable))?;
        let mode = meta.permissions().mode() & MODE_MASK;
        if meta.is_dir() {
            listing.insert(TreeEntry { kind: EntryKind::Dir, mode, size: 0, sha256: [0; 32], path: path.clone() });
            walk(&child.path(), &path, listing)?;
        } else if meta.is_file() {
            let sha256 = hash_file(&child.path()).map_err(|_| mismatch(&path, MismatchKind::Unreadable))?;
            listing.insert(TreeEntry { kind: EntryKind::File, mode, size: meta.len(), sha256, path });
        } else {
            return Err(mismatch(&path, MismatchKind::Type));
        }
    }
    Ok(())
}

/// The sha256 of a file, read in 1 MiB chunks.
pub(crate) fn hash_file(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; READ_CHUNK];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buffer[..read]);
    }
}

/// Lowercase hex of a hash.
pub(crate) fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn mismatch(path: &str, what: MismatchKind) -> TreeMismatch {
    TreeMismatch { path: path.to_owned(), what }
}

#[cfg(test)]
#[path = "tree_digest_tests.rs"]
mod tests;

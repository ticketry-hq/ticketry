//! Derive local design-file observations from an authorized Module folder.

use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use ticketry_board_sync::MAX_BOARD_FILE_BYTES;

use crate::GitPort;

pub(super) async fn tracked_files(folder: &Path) -> Option<BTreeSet<PathBuf>> {
    let git = GitPort::new()
        .run(&["ls-files", "--cached", "-z", "--", "spec"], folder)
        .await
        .ok()?;
    if git.succeeded && git.stdout_valid_utf8 && !git.stdout_truncated {
        return Some(
            git.stdout
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect(),
        );
    }
    git.stderr
        .contains("not a git repository")
        .then(BTreeSet::new)
}

pub(super) fn discovered(root: &Path, directory: &Path, paths: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            discovered(root, &path, paths);
        } else if kind.is_file() && ticketry_documents::media_type(&path).is_some() {
            if let Some(path) = path.strip_prefix(root).ok().and_then(Path::to_str) {
                paths.insert(path.to_owned());
            }
        }
    }
}

pub(super) enum Observation {
    Absent,
    File { digest: String, bytes: Vec<u8> },
    Oversized(u64),
    Unavailable,
}

/// A symlink or oversized file never becomes a deletion.
pub(super) fn observe(root: &Path, path: &Path) -> Result<Observation, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Observation::Absent)
        }
        Err(_) => return Ok(Observation::Unavailable),
    };
    if !meta.is_file() {
        return Ok(Observation::Unavailable);
    }
    if !path
        .canonicalize()
        .is_ok_and(|path| root.canonicalize().is_ok_and(|root| path.starts_with(root)))
    {
        return Ok(Observation::Unavailable);
    }
    if meta.len() > MAX_BOARD_FILE_BYTES {
        return Ok(Observation::Oversized(meta.len()));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|error| error.to_string())?
        .take(MAX_BOARD_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BOARD_FILE_BYTES {
        return Ok(Observation::Oversized(bytes.len() as u64));
    }
    let digest = ticketry_documents::digest(&bytes);
    Ok(Observation::File { bytes, digest })
}

//! Derive local design-file observations from an authorized Module folder.

use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

use ticketry_board_sync::MAX_BOARD_FILE_BYTES;

use super::remembered_digests::{forget, recall, remember, FileStamp};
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
    File { digest: String },
    Oversized(u64),
    Unavailable,
}

/// What `path` holds now. A file unchanged since it was last read keeps its
/// remembered digest and is not read again.
pub(super) fn observe(root: &Path, path: &Path) -> Result<Observation, String> {
    examine(root, path).map(|(observation, _)| observation)
}

/// The content behind an observed digest. `None` when the file has changed.
pub(super) fn read_content(
    root: &Path,
    path: &Path,
    observed: &str,
) -> Result<Option<Vec<u8>>, String> {
    forget(path);
    Ok(match examine(root, path)? {
        (Observation::File { digest }, bytes) if digest == observed => bytes,
        _ => None,
    })
}

/// A symlink or oversized file never becomes a deletion. Bytes come back only
/// when the file had to be read.
fn examine(root: &Path, path: &Path) -> Result<(Observation, Option<Vec<u8>>), String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            forget(path);
            return Ok((Observation::Absent, None));
        }
        Err(_) => return Ok((Observation::Unavailable, None)),
    };
    if !meta.is_file() {
        return Ok((Observation::Unavailable, None));
    }
    if !path
        .canonicalize()
        .is_ok_and(|path| root.canonicalize().is_ok_and(|root| path.starts_with(root)))
    {
        return Ok((Observation::Unavailable, None));
    }
    if meta.len() > MAX_BOARD_FILE_BYTES {
        return Ok((Observation::Oversized(meta.len()), None));
    }
    if let Some(digest) = recall(path, FileStamp::from(&meta)) {
        return Ok((Observation::File { digest }, None));
    }
    let started = SystemTime::now();
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let before = file.metadata().map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_BOARD_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BOARD_FILE_BYTES {
        return Ok((Observation::Oversized(bytes.len() as u64), None));
    }
    let after = file.metadata().map_err(|error| error.to_string())?;
    let digest = ticketry_documents::digest(&bytes);
    remember(
        path,
        FileStamp::from(&before),
        FileStamp::from(&after),
        started,
        &digest,
    );
    Ok((Observation::File { digest }, Some(bytes)))
}

#[cfg(test)]
mod tests {
    use std::{fs::FileTimes, thread::sleep, time::Duration};

    use super::*;

    fn digest(root: &Path, path: &Path) -> (String, bool) {
        match examine(root, path).unwrap() {
            (Observation::File { digest }, bytes) => (digest, bytes.is_some()),
            _ => panic!("expected a file"),
        }
    }

    #[test]
    fn an_unchanged_file_is_read_once_and_a_hidden_edit_is_still_seen() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let path = root.join("plan.md");
        fs::write(&path, "first").unwrap();
        let written = fs::metadata(&path).unwrap().modified().unwrap();
        sleep(Duration::from_millis(2_100));

        let (first, read) = digest(root, &path);
        assert!(read);
        assert_eq!(digest(root, &path), (first.clone(), false));
        assert_eq!(
            read_content(root, &path, &first).unwrap().as_deref(),
            Some(b"first".as_slice())
        );

        // Same length and the same modification time.
        fs::write(&path, "other").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(written))
            .unwrap();
        let (edited, read) = digest(root, &path);
        assert!(read);
        assert_ne!(edited, first);
        assert_eq!(read_content(root, &path, &first).unwrap(), None);

        fs::remove_file(&path).unwrap();
        assert!(matches!(observe(root, &path).unwrap(), Observation::Absent));
    }
}

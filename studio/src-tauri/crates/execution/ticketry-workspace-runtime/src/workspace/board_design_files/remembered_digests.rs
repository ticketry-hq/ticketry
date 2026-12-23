//! Remember the digest of a design file that has not changed since it was
//! read.
//!
//! Every Board link round runs two passes over every shared file. Reading
//! and hashing gigabytes each time kept a Mac silent for longer than its peer
//! waits for a reply, so the link dropped in every round.

use std::{
    collections::HashMap,
    fs::Metadata,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard},
    time::{Duration, SystemTime},
};

/// A file written this recently could change again within one timestamp step,
/// so it is read again until it settles.
const SETTLED_AFTER: Duration = Duration::from_secs(2);

static DIGESTS: LazyLock<Mutex<HashMap<PathBuf, Remembered>>> = LazyLock::new(Default::default);

struct Remembered {
    stamp: FileStamp,
    digest: String,
}

/// What the file system changes whenever a file's content does. The change
/// time cannot be set by a program, so an edit that restores the
/// modification time still differs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct FileStamp {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl From<&Metadata> for FileStamp {
    fn from(meta: &Metadata) -> Self {
        Self {
            device: meta.dev(),
            inode: meta.ino(),
            size: meta.size(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

impl FileStamp {
    fn settled(&self, now: SystemTime) -> bool {
        let changed = Duration::new(
            u64::try_from(self.changed.0).unwrap_or(0),
            u32::try_from(self.changed.1).unwrap_or(0),
        );
        now.duration_since(SystemTime::UNIX_EPOCH + changed)
            .is_ok_and(|age| age >= SETTLED_AFTER)
    }
}

pub(super) fn recall(path: &Path, stamp: FileStamp) -> Option<String> {
    digests()
        .get(path)
        .filter(|remembered| remembered.stamp == stamp)
        .map(|remembered| remembered.digest.clone())
}

/// `before` and `after` are the file's stamps around the read, and `started`
/// is when the read began.
pub(super) fn remember(
    path: &Path,
    before: FileStamp,
    after: FileStamp,
    started: SystemTime,
    digest: &str,
) {
    if before == after && before.settled(started) {
        digests().insert(
            path.to_owned(),
            Remembered {
                stamp: before,
                digest: digest.to_owned(),
            },
        );
    } else {
        forget(path);
    }
}

pub(super) fn forget(path: &Path) {
    digests().remove(path);
}

fn digests() -> MutexGuard<'static, HashMap<PathBuf, Remembered>> {
    DIGESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(changed: i64) -> FileStamp {
        FileStamp {
            device: 1,
            inode: 2,
            size: 3,
            modified: (100, 0),
            changed: (changed, 0),
        }
    }

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn a_settled_file_is_recalled_until_its_stamp_changes() {
        let path = Path::new("/remembered-digests/settled");
        remember(path, stamp(100), stamp(100), at(102), "digest");
        assert_eq!(recall(path, stamp(100)).as_deref(), Some("digest"));
        assert_eq!(recall(path, stamp(101)), None);
        forget(path);
        assert_eq!(recall(path, stamp(100)), None);
    }

    #[test]
    fn a_file_written_moments_ago_or_during_the_read_is_not_remembered() {
        let path = Path::new("/remembered-digests/unsettled");
        remember(path, stamp(100), stamp(100), at(101), "digest");
        assert_eq!(recall(path, stamp(100)), None);
        remember(path, stamp(100), stamp(105), at(110), "digest");
        assert_eq!(recall(path, stamp(100)), None);
        assert_eq!(recall(path, stamp(105)), None);
    }
}

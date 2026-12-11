//! Settle a verified whole-file version under the Mac's own Module folder.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::workspace::document_save::staging;

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Materialization {
    Unchanged,
    Applied,
    LocalEdit { digest: Option<String> },
}

/// The design root is supplied by the registry on this Mac. Only the path
/// within that root and the already-verified file bytes travel over the link.
pub(super) fn materialize(
    local_module: &Path,
    local_design_root: &Path,
    relative_path: &str,
    previous_digest: Option<&str>,
    bytes: Option<&[u8]>,
) -> io::Result<Materialization> {
    if !ticketry_board_sync::valid_board_relative_path(relative_path) {
        return Err(invalid());
    }
    let relative = Path::new(relative_path);
    let root = local_design_root
        .strip_prefix(local_module)
        .map_err(|_| invalid())?;
    if root.components().next() != Some(Component::Normal("spec".as_ref())) {
        return Err(invalid());
    }
    let module = local_module.canonicalize()?;
    let path = root.join(relative);
    let directory = prepare_directory(&module, path.parent().ok_or_else(invalid)?)?;
    let target = directory.join(path.file_name().ok_or_else(invalid)?);
    let wanted = bytes.map(ticketry_documents::digest);
    let observed = file_digest(&target)?;
    if observed == wanted {
        return Ok(Materialization::Unchanged);
    }
    if observed.as_deref() != previous_digest {
        return Ok(Materialization::LocalEdit { digest: observed });
    }
    let Some(bytes) = bytes else {
        let latest = file_digest(&target)?;
        if latest != observed {
            return Ok(Materialization::LocalEdit { digest: latest });
        }
        fs::remove_file(target)?;
        return Ok(Materialization::Applied);
    };
    let step = uuid::Uuid::new_v4().simple().to_string();
    let temporary = staging::staging_path(&directory, &step);
    let settle = || {
        staging::stage(&temporary, bytes)?;
        let latest = file_digest(&target)?;
        if latest != observed {
            return Ok(Materialization::LocalEdit { digest: latest });
        }
        staging::commit(&temporary, &target)?;
        Ok(Materialization::Applied)
    };
    let result = settle();
    staging::discard(&temporary);
    result
}

/// Ensure that neither a symlink nor an occupied path can redirect board files.
/// A missing directory is safe to create when materializing a received file.
pub(super) fn directory_chain_is_local(module: &Path, directory: &Path) -> bool {
    let Ok(relative) = directory.strip_prefix(module) else {
        return false;
    };
    let mut current = module.to_owned();
    for segment in relative.components() {
        let Component::Normal(segment) = segment else {
            return false;
        };
        current.push(segment);
        match fs::symlink_metadata(&current) {
            Ok(entry) if entry.is_dir() => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            _ => return false,
        }
    }
    true
}

fn prepare_directory(base: &Path, relative: &Path) -> io::Result<PathBuf> {
    let mut directory = base.to_path_buf();
    for segment in relative.components() {
        let Component::Normal(segment) = segment else {
            return Err(invalid());
        };
        directory.push(segment);
        if let Err(error) = fs::create_dir(&directory) {
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
        if !fs::symlink_metadata(&directory)?.is_dir() {
            return Err(invalid());
        }
    }
    Ok(directory)
}

fn file_digest(path: &Path) -> io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(entry)
            if entry.is_file() && entry.len() <= ticketry_board_sync::MAX_BOARD_FILE_BYTES =>
        {
            fs::read(path).map(|bytes| Some(ticketry_documents::digest(&bytes)))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(_) => Err(invalid()),
        Err(error) => Err(error),
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "Invalid path in the ticket's design directory",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_bytes_only_replace_an_observed_version_inside_the_design_directory() {
        let directory = tempfile::tempdir().unwrap();
        let module = directory.path();
        let root = module.join("spec/module--1234/T23--story");
        let rel = "notes/design.md";
        assert_eq!(
            materialize(module, &root, rel, None, Some(b"first")).unwrap(),
            Materialization::Applied
        );
        assert_eq!(
            materialize(module, &root, rel, None, Some(b"first")).unwrap(),
            Materialization::Unchanged
        );
        fs::write(root.join(rel), b"local work").unwrap();
        let local = ticketry_documents::digest(b"local work");
        assert_eq!(
            materialize(
                module,
                &root,
                rel,
                Some(&ticketry_documents::digest(b"first")),
                Some(b"remote")
            )
            .unwrap(),
            Materialization::LocalEdit {
                digest: Some(local.clone())
            }
        );
        assert_eq!(fs::read(root.join(rel)).unwrap(), b"local work");
        assert_eq!(
            materialize(module, &root, rel, Some(&local), Some(b"remote")).unwrap(),
            Materialization::Applied
        );
        assert_eq!(
            materialize(
                module,
                &root,
                rel,
                Some(&ticketry_documents::digest(b"remote")),
                None
            )
            .unwrap(),
            Materialization::Applied
        );
        assert!(materialize(module, &root, "../outside.md", None, Some(b"bad")).is_err());
        let elsewhere = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), root.join("symlink")).unwrap();
        assert!(materialize(module, &root, "symlink/outside.md", None, Some(b"bad")).is_err());
        assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
    }
}

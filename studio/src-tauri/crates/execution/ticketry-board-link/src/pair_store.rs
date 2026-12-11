//! Owner-only key files for enrolled pairs. A different key or T3 environment
//! cannot replace an existing enrollment through an interrupted join retry.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use ring::digest::{Context, SHA256};
use zeroize::Zeroizing;

use crate::pair_identity::{valid_id, MAX_ID_BYTES};

const KEY_RECORD_BYTES: u64 = 64;

struct PairRecord {
    key: Zeroizing<[u8; 32]>,
    environment: Option<String>,
}

pub(crate) fn load(
    data_dir: &Path,
    local_mac: &str,
    peer_mac: &str,
    peer_environment: &str,
) -> io::Result<Option<Zeroizing<[u8; 32]>>> {
    validate_identity(peer_environment)?;
    let (path, scope) = location(data_dir, local_mac, peer_mac)?;
    Ok(read_record(&path, scope, Some(peer_environment))?.map(|record| record.key))
}

pub(crate) fn peer_environment(
    data_dir: &Path,
    local_mac: &str,
    peer_mac: &str,
) -> io::Result<Option<String>> {
    let (path, scope) = location(data_dir, local_mac, peer_mac)?;
    Ok(read_record(&path, scope, None)?.and_then(|record| record.environment))
}

pub(crate) fn store(
    data_dir: &Path,
    local_mac: &str,
    peer_mac: &str,
    peer_environment: &str,
    key: &[u8; 32],
) -> io::Result<()> {
    validate_identity(peer_environment)?;
    let (path, scope) = location(data_dir, local_mac, peer_mac)?;
    let directory = path.parent().expect("pair key path has a directory");
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    verify_directory(directory)?;
    let mut candidate = tempfile::NamedTempFile::new_in(directory)?;
    candidate.write_all(scoped_digest(scope.clone(), peer_environment).as_ref())?;
    candidate.write_all(key)?;
    candidate.write_all(peer_environment.as_bytes())?;
    candidate.as_file().sync_all()?;
    match candidate.persist_noclobber(&path) {
        Ok(_) => {}
        Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
            if read_record(&path, scope, Some(peer_environment))?
                .as_ref()
                .map(|record| &*record.key)
                != Some(key)
            {
                return Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "a different Board pair is already enrolled",
                ));
            }
        }
        Err(error) => return Err(error.error),
    }
    File::open(directory)?.sync_all()
}

fn verify_directory(directory: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(directory)?;
    if metadata.is_dir() && owner_only(&metadata) {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "pair key directory is not private",
        ))
    }
}

fn owner_only(metadata: &fs::Metadata) -> bool {
    // SAFETY: geteuid reads the current process's effective user ID.
    metadata.uid() == unsafe { libc::geteuid() } && metadata.permissions().mode() & 0o077 == 0
}

fn read_record(
    path: &Path,
    scope: Context,
    expected_environment: Option<&str>,
) -> io::Result<Option<PairRecord>> {
    match verify_directory(path.parent().expect("pair key path has a directory")) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    let length = metadata.len();
    if !metadata.is_file()
        || !(KEY_RECORD_BYTES..=KEY_RECORD_BYTES + MAX_ID_BYTES as u64).contains(&length)
        || !owner_only(&metadata)
    {
        return Err(invalid_record());
    }
    let mut actual_scope = [0; 32];
    file.read_exact(&mut actual_scope)?;
    let mut key = Zeroizing::new([0; 32]);
    file.read_exact(&mut *key)?;
    let environment_length = (length - KEY_RECORD_BYTES) as usize;
    let mut environment_bytes = [0; MAX_ID_BYTES];
    let environment_bytes = &mut environment_bytes[..environment_length];
    file.read_exact(environment_bytes)?;
    if file.read(&mut [0])? != 0 {
        return Err(invalid_record());
    }
    // The legacy record has only the scope and key. A caller with a verified
    // environment can still check the scope, but it has no discoverable ID.
    let environment = if environment_bytes.is_empty() {
        None
    } else {
        if !valid_id(environment_bytes) {
            return Err(invalid_record());
        }
        Some(std::str::from_utf8(environment_bytes).map_err(|_| invalid_record())?)
    };
    let Some(bound_environment) = environment.or(expected_environment) else {
        return Ok(None);
    };
    if expected_environment.is_some_and(|expected| expected != bound_environment)
        || scoped_digest(scope, bound_environment).as_ref() != actual_scope.as_slice()
    {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "Board pair identity changed",
        ));
    }
    Ok(Some(PairRecord {
        key,
        environment: environment.map(str::to_owned),
    }))
}

fn location(data_dir: &Path, local_mac: &str, peer_mac: &str) -> io::Result<(PathBuf, Context)> {
    validate_identity(local_mac)?;
    validate_identity(peer_mac)?;
    if local_mac == peer_mac {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid Board pair identity",
        ));
    }
    let mut context = Context::new(&SHA256);
    context.update(b"ticketry-board-pair-key-v1");
    for id in [local_mac, peer_mac] {
        context.update(&[id.len() as u8]);
        context.update(id.as_bytes());
    }
    let name: String = context
        .clone()
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let path = data_dir.join("chat-host").join("board-pairs").join(name);
    Ok((path, context))
}

fn scoped_digest(mut context: Context, environment: &str) -> ring::digest::Digest {
    context.update(&[environment.len() as u8]);
    context.update(environment.as_bytes());
    context.finish()
}

fn validate_identity(id: &str) -> io::Result<()> {
    if valid_id(id.as_bytes()) {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid Board pair identity",
        ))
    }
}

fn invalid_record() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid Board pair key file")
}

#[cfg(test)]
#[path = "pair_store_tests.rs"]
mod tests;

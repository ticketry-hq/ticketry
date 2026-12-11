//! Private, incarnation-scoped pending introductions received from the
//! authenticated Board source. Established pair keys stay in Board Link.

use std::{
    collections::HashSet,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use ticketry_board_link::{BoardPeerIdentity, BoardPeerIntroduction, EstablishedPair};

const MAX_RECORD_BYTES: u64 = 4096;
// The desktop data-directory guard excludes other writers. Serialize local
// replacements and completion so a finished enrollment cannot be recreated.
static RECORD_WRITES: Mutex<()> = Mutex::new(());

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct IntroductionIdentity {
    pub(super) mac_id: String,
    pub(super) environment_id: String,
}

impl IntroductionIdentity {
    pub(super) fn as_peer(&self) -> BoardPeerIdentity<'_> {
        BoardPeerIdentity {
            mac_id: &self.mac_id,
            environment_id: &self.environment_id,
        }
    }

    fn matches(&self, identity: BoardPeerIdentity<'_>) -> bool {
        self.mac_id == identity.mac_id && self.environment_id == identity.environment_id
    }
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct BoardIntroductionOffer {
    pub(super) issuer: IntroductionIdentity,
    pub(super) recipient: IntroductionIdentity,
    pub(super) candidate: IntroductionIdentity,
    pub(super) recipient_tag: [u8; 32],
    pub(super) candidate_tag: [u8; 32],
}

impl BoardIntroductionOffer {
    pub(super) fn introduction(&self) -> BoardPeerIntroduction<'_> {
        BoardPeerIntroduction {
            issuer: self.issuer.as_peer(),
            recipient: self.recipient.as_peer(),
            candidate: self.candidate.as_peer(),
            tag: &self.recipient_tag,
        }
    }

    fn verify(&self, data_dir: &Path) -> io::Result<()> {
        EstablishedPair::verify_introduction(
            data_dir,
            self.issuer.as_peer(),
            self.candidate.as_peer(),
            self.recipient.as_peer(),
            &self.candidate_tag,
        )
    }
}

/// A broken or absent unrelated enrollment does not prevent introducing
/// other peers or serving the authenticated join snapshot.
pub(super) fn issue(
    data_dir: &Path,
    issuer: &IntroductionIdentity,
    candidate: &IntroductionIdentity,
    recipient_mac: &str,
) -> Option<BoardIntroductionOffer> {
    if recipient_mac == issuer.mac_id || recipient_mac == candidate.mac_id {
        return None;
    }
    let environment_id =
        EstablishedPair::peer_environment(data_dir, &issuer.mac_id, recipient_mac).ok()??;
    let recipient = IntroductionIdentity {
        mac_id: recipient_mac.to_owned(),
        environment_id,
    };
    let recipient_tag = EstablishedPair::issue_introduction(
        data_dir,
        issuer.as_peer(),
        recipient.as_peer(),
        candidate.as_peer(),
    )
    .ok()?;
    let candidate_tag = EstablishedPair::issue_introduction(
        data_dir,
        issuer.as_peer(),
        candidate.as_peer(),
        recipient.as_peer(),
    )
    .ok()?;
    Some(BoardIntroductionOffer {
        issuer: issuer.clone(),
        recipient,
        candidate: candidate.clone(),
        recipient_tag,
        candidate_tag,
    })
}

/// Save offers received from the actual authenticated join source. Retry
/// confirms the same record, and a different offer cannot replace it.
pub(super) fn remember(
    data_dir: &Path,
    issuer: BoardPeerIdentity<'_>,
    candidate: BoardPeerIdentity<'_>,
    offers: &[BoardIntroductionOffer],
) -> io::Result<()> {
    // Check every claim before creating any pending records.
    let mut recipients = HashSet::new();
    for offer in offers {
        if !offer.issuer.matches(issuer)
            || !offer.candidate.matches(candidate)
            || !recipients.insert(offer.recipient.mac_id.as_str())
        {
            return Err(invalid());
        }
        offer.verify(data_dir)?;
    }
    if offers.is_empty() {
        return Ok(());
    }

    let _guard = RECORD_WRITES
        .lock()
        .expect("Board introduction records lock");
    let folder = private_folder(data_dir, candidate.mac_id)?;
    for offer in offers {
        save(data_dir, &folder, offer, false)?;
    }
    sync_folders(&folder)
}

pub(super) fn remember_refreshed(
    data_dir: &Path,
    issuer: BoardPeerIdentity<'_>,
    candidate: BoardPeerIdentity<'_>,
    offer: &BoardIntroductionOffer,
    departed: &[String],
) -> io::Result<()> {
    if !offer.issuer.matches(issuer) || !offer.candidate.matches(candidate) {
        return Err(invalid());
    }
    offer.verify(data_dir)?;

    let _guard = RECORD_WRITES
        .lock()
        .expect("Board introduction records lock");
    let peer = offer.recipient.mac_id.as_str();
    if EstablishedPair::peer_environment(data_dir, candidate.mac_id, peer)?.is_some() {
        return Ok(());
    }
    let previous = pending(data_dir, candidate.mac_id, peer)?;
    if let Some(previous) = &previous {
        if !departed.contains(&previous.issuer.mac_id)
            || previous.candidate != offer.candidate
            || previous.recipient != offer.recipient
        {
            return Ok(());
        }
    }
    let folder = private_folder(data_dir, candidate.mac_id)?;
    save(data_dir, &folder, offer, previous.is_some())?;
    sync_folders(&folder)
}

fn private_folder(data_dir: &Path, local_mac: &str) -> io::Result<PathBuf> {
    let folder = folder(data_dir, local_mac)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    verify_folders(data_dir, &folder)?;
    Ok(folder)
}

fn sync_folders(folder: &Path) -> io::Result<()> {
    for directory in folder.ancestors().take(3) {
        File::open(directory)?.sync_all()?;
    }
    Ok(())
}

pub(super) fn pending(
    data_dir: &Path,
    local_mac: &str,
    peer_mac: &str,
) -> io::Result<Option<BoardIntroductionOffer>> {
    let folder = folder(data_dir, local_mac)?;
    let path = record_path(&folder, peer_mac)?;
    let Some(record) = read(data_dir, &folder, &path)? else {
        return Ok(None);
    };
    if record.candidate.mac_id != local_mac || record.recipient.mac_id != peer_mac {
        return Err(invalid());
    }
    record.verify(data_dir)?;
    Ok(Some(record))
}

pub(super) fn completed(data_dir: &Path, local_mac: &str, peer_mac: &str) -> io::Result<()> {
    let _guard = RECORD_WRITES
        .lock()
        .expect("Board introduction records lock");
    let folder = folder(data_dir, local_mac)?;
    let path = record_path(&folder, peer_mac)?;
    match verify_folders(data_dir, &folder).and_then(|()| fs::remove_file(path)) {
        Ok(()) => File::open(folder)?.sync_all(),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn save(
    data_dir: &Path,
    folder: &Path,
    offer: &BoardIntroductionOffer,
    replace_departed: bool,
) -> io::Result<()> {
    let path = record_path(folder, &offer.recipient.mac_id)?;
    let bytes = serde_json::to_vec(offer).map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_RECORD_BYTES {
        return Err(invalid());
    }
    let staged = folder.join(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&staged)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        if replace_departed {
            return fs::rename(&staged, &path);
        }
        match fs::hard_link(&staged, &path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                if read(data_dir, folder, &path)?.as_ref() == Some(offer) {
                    Ok(())
                } else {
                    Err(invalid())
                }
            }
            Err(error) => Err(error),
        }
    })();
    let _ = fs::remove_file(&staged);
    result
}

fn read(data_dir: &Path, folder: &Path, path: &Path) -> io::Result<Option<BoardIntroductionOffer>> {
    let metadata = match verify_folders(data_dir, folder).and_then(|()| fs::symlink_metadata(path))
    {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() > MAX_RECORD_BYTES || !owner_only(data_dir, &metadata)?
    {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_RECORD_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RECORD_BYTES {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| invalid())
}

fn folder(data_dir: &Path, local_mac: &str) -> io::Result<PathBuf> {
    verify_id(local_mac)?;
    Ok(data_dir
        .join("chat-host")
        .join("board-introductions")
        .join(local_mac))
}

fn record_path(folder: &Path, peer_mac: &str) -> io::Result<PathBuf> {
    verify_id(peer_mac)?;
    Ok(folder.join(format!("{peer_mac}.json")))
}

fn verify_id(id: &str) -> io::Result<()> {
    if (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn verify_folders(data_dir: &Path, folder: &Path) -> io::Result<()> {
    let parent = folder.parent().ok_or_else(invalid)?;
    for path in [parent, folder] {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_dir() || !owner_only(data_dir, &metadata)? {
            return Err(invalid());
        }
    }
    Ok(())
}

fn owner_only(data_dir: &Path, metadata: &fs::Metadata) -> io::Result<bool> {
    Ok(metadata.uid() == fs::metadata(data_dir)?.uid()
        && metadata.permissions().mode() & 0o077 == 0)
}

fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::PermissionDenied,
        "Board introduction record refused",
    )
}

#[cfg(test)]
#[path = "board_introductions_tests.rs"]
mod tests;

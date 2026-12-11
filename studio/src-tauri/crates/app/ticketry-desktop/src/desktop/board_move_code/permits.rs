//! Immutable destination approvals and code receipts, local to this installation.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use serde::{de::DeserializeOwned, Serialize};
use ticketry_workspace_runtime::MoveCodeTransfer;
use uuid::Uuid;

use super::{matches_transfer, ConfirmedBy, ConfirmedMoveCode};

const MAX_RECORD_BYTES: u64 = 4 * 1024;

/// Proof that the conversation coordinator observed the source's acknowledged
/// Send to. It is deliberately absent from the Board command wire format.
pub(in crate::desktop) struct SourceMoveAcknowledgement {
    intent: ConfirmedMoveCode,
}

impl SourceMoveAcknowledgement {
    /// The coordinator lends the peer identity from its admitted prepare
    /// exchange and the environment bound to that peer's enrolled pair.
    #[allow(dead_code)]
    pub(in crate::desktop) fn from_authenticated_prepare(
        permit: ConfirmedMoveCode,
        authenticated_source_mac: &str,
        source_environment: &str,
    ) -> io::Result<Self> {
        if permit.confirmed_by != ConfirmedBy::Source
            || permit.source_mac != authenticated_source_mac
            || permit.source_environment != source_environment
            || !valid_permit(&permit)
        {
            return Err(refused());
        }
        Ok(Self { intent: permit })
    }
}

pub(in crate::desktop) struct MoveCodePermitStore<'a> {
    data_directory: &'a Path,
    folder: PathBuf,
}

#[derive(PartialEq, Eq)]
pub(super) enum TransferState {
    Unbound,
    Bound,
    Applied,
}

#[allow(dead_code)] // The conversation coordinator supplies authority before composing the store.
impl<'a> MoveCodePermitStore<'a> {
    pub(in crate::desktop) fn new(data_directory: &'a Path) -> Self {
        Self {
            data_directory,
            folder: data_directory.join("board-move-code"),
        }
    }

    pub(in crate::desktop) fn record_local_move_here(
        &self,
        permit: &ConfirmedMoveCode,
    ) -> io::Result<()> {
        if permit.confirmed_by != ConfirmedBy::Destination {
            return Err(refused());
        }
        self.save_permit(permit)
    }

    pub(in crate::desktop) fn record_acknowledged_send_to(
        &self,
        permit: &ConfirmedMoveCode,
        acknowledgement: &SourceMoveAcknowledgement,
    ) -> io::Result<()> {
        if permit.confirmed_by != ConfirmedBy::Source || acknowledgement.intent != *permit {
            return Err(refused());
        }
        self.save_permit(permit)
    }

    pub(in crate::desktop) fn load(
        &self,
        operation_id: &str,
    ) -> io::Result<Option<ConfirmedMoveCode>> {
        let path = self.path(operation_id, "permit")?;
        let permit: Option<ConfirmedMoveCode> = self.read(&path)?;
        if let Some(permit) = &permit {
            if !valid_permit(permit) || self.path(&permit.scope.operation_id, "permit")? != path {
                return Err(refused());
            }
        }
        Ok(permit)
    }

    pub(super) fn transfer_state(
        &self,
        permit: &ConfirmedMoveCode,
        transfer: &MoveCodeTransfer,
    ) -> io::Result<TransferState> {
        self.require_exact_permit(permit, transfer)?;
        match self.read::<MoveCodeTransfer>(&self.path(&permit.scope.operation_id, "transfer")?)? {
            Some(saved) if &saved == transfer => {}
            None => return Ok(TransferState::Unbound),
            _ => return Err(refused()),
        }
        let applied_path = self.path(&permit.scope.operation_id, "applied")?;
        match self.read::<MoveCodeTransfer>(&applied_path)? {
            Some(applied) if &applied == transfer => Ok(TransferState::Applied),
            Some(_) => Err(refused()),
            None => Ok(TransferState::Bound),
        }
    }

    pub(super) fn bind_transfer(
        &self,
        permit: &ConfirmedMoveCode,
        transfer: &MoveCodeTransfer,
    ) -> io::Result<()> {
        self.require_exact_permit(permit, transfer)?;
        self.save(
            &self.path(&permit.scope.operation_id, "transfer")?,
            transfer,
        )
    }

    pub(super) fn mark_applied(
        &self,
        permit: &ConfirmedMoveCode,
        transfer: &MoveCodeTransfer,
    ) -> io::Result<()> {
        match self.transfer_state(permit, transfer)? {
            TransferState::Unbound => Err(refused()),
            TransferState::Applied => Ok(()),
            TransferState::Bound => {
                self.save(&self.path(&permit.scope.operation_id, "applied")?, transfer)
            }
        }
    }

    pub(in crate::desktop) fn applied_transfer(
        &self,
        permit: &ConfirmedMoveCode,
    ) -> io::Result<Option<MoveCodeTransfer>> {
        if self.load(&permit.scope.operation_id)?.as_ref() != Some(permit) {
            return Err(refused());
        }
        let applied = self.read(&self.path(&permit.scope.operation_id, "applied")?)?;
        if let Some(transfer) = &applied {
            if self.transfer_state(permit, transfer)? != TransferState::Applied {
                return Err(refused());
            }
        }
        Ok(applied)
    }

    fn require_exact_permit(
        &self,
        permit: &ConfirmedMoveCode,
        transfer: &MoveCodeTransfer,
    ) -> io::Result<()> {
        if self.load(&permit.scope.operation_id)?.as_ref() == Some(permit)
            && matches_transfer(&permit.scope, transfer)
        {
            Ok(())
        } else {
            Err(refused())
        }
    }

    fn save_permit(&self, permit: &ConfirmedMoveCode) -> io::Result<()> {
        if !valid_permit(permit) {
            return Err(refused());
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.folder)?;
        self.save(&self.path(&permit.scope.operation_id, "permit")?, permit)?;
        File::open(self.data_directory)?.sync_all()
    }

    fn path(&self, operation_id: &str, kind: &str) -> io::Result<PathBuf> {
        let operation = Uuid::parse_str(operation_id).map_err(|_| refused())?;
        Ok(self
            .folder
            .join(format!("{}.{}.json", operation.simple(), kind)))
    }

    fn save<T: DeserializeOwned + PartialEq + Serialize>(
        &self,
        path: &Path,
        record: &T,
    ) -> io::Result<()> {
        self.verify_folder()?;
        let bytes = serde_json::to_vec(record).map_err(|_| refused())?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            return Err(refused());
        }
        let staged = self
            .folder
            .join(format!(".{}.tmp", Uuid::new_v4().simple()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staged)?;
        let result = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            match fs::hard_link(&staged, path) {
                Ok(()) => {}
                Err(error)
                    if error.kind() == ErrorKind::AlreadyExists
                        && self.read::<T>(path)?.as_ref() == Some(record) => {}
                Err(error) => return Err(error),
            }
            File::open(&self.folder)?.sync_all()
        })();
        let _ = fs::remove_file(&staged);
        result
    }

    fn read<T: DeserializeOwned>(&self, path: &Path) -> io::Result<Option<T>> {
        let metadata = match self
            .verify_folder()
            .and_then(|()| fs::symlink_metadata(path))
        {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !metadata.is_file() || !self.owner_only(&metadata)? || metadata.len() > MAX_RECORD_BYTES
        {
            return Err(refused());
        }
        let file = File::open(path)?;
        let opened = file.metadata()?;
        let current = fs::symlink_metadata(path)?;
        if !current.is_file()
            || !opened.is_file()
            || !self.owner_only(&opened)?
            || opened.ino() != metadata.ino()
            || opened.dev() != metadata.dev()
            || current.ino() != opened.ino()
            || current.dev() != opened.dev()
        {
            return Err(refused());
        }
        let mut bytes = Vec::new();
        file.take(MAX_RECORD_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            return Err(refused());
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| refused())
    }

    fn verify_folder(&self) -> io::Result<()> {
        let metadata = fs::symlink_metadata(&self.folder)?;
        if metadata.is_dir() && self.owner_only(&metadata)? {
            Ok(())
        } else {
            Err(refused())
        }
    }

    fn owner_only(&self, metadata: &fs::Metadata) -> io::Result<bool> {
        Ok(metadata.uid() == fs::metadata(self.data_directory)?.uid()
            && metadata.permissions().mode() & 0o077 == 0)
    }
}

fn valid_permit(permit: &ConfirmedMoveCode) -> bool {
    permit.scope.valid()
        && permit.source_mac != permit.destination_mac
        && permit.source_environment != permit.destination_environment
        && [
            &permit.source_mac,
            &permit.destination_mac,
            &permit.source_environment,
            &permit.destination_environment,
        ]
        .iter()
        .all(|id| {
            (1..=128).contains(&id.len())
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
}

fn refused() -> io::Error {
    io::Error::new(
        ErrorKind::PermissionDenied,
        "Board Move code permit refused",
    )
}

#[cfg(test)]
#[path = "permit_tests.rs"]
mod tests;

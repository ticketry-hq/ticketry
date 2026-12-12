//! An exact, installation-local source Move survives loss of either reply.

use std::{
    collections::HashMap,
    fs::{self, DirBuilder, File},
    io::{self, ErrorKind, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak},
};

use serde::{Deserialize, Serialize};
use ticketry_runs::BoardChatMove;
use ticketry_workspace_runtime::MoveCodeTransfer;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use uuid::Uuid;

use super::board_commands::move_code::ConfirmedMoveCode;

const MAX_PLAN_BYTES: u64 = 32 * 1024;
type ScopeLocks = Mutex<HashMap<PathBuf, Weak<AsyncMutex<()>>>>;
static SOURCE_LOCKS: LazyLock<ScopeLocks> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceMovePlan {
    pub(super) permit: ConfirmedMoveCode,
    pub(super) code: Option<MoveCodeTransfer>,
    pub(super) source: Option<SourceChat>,
    pub(super) receipt: Option<BoardChatMove>,
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceChat {
    pub(super) thread_id: String,
    pub(super) workflow_chat: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct BoundTransfer {
    permit: ConfirmedMoveCode,
    transfer: MoveCodeTransfer,
}

pub(super) struct SourceMoveJournal {
    owner: u32,
    folder: PathBuf,
    file: PathBuf,
    transfer_file: PathBuf,
    unretired_file: PathBuf,
    transfer_missing_at_lock: bool,
    _guard: OwnedMutexGuard<()>,
}

impl SourceMoveJournal {
    pub(super) fn lock(data_directory: &Path, permit: &ConfirmedMoveCode) -> io::Result<Self> {
        let mac = identifier(&permit.source_mac)?;
        let task = identifier(&permit.scope.task_id)?;
        let operation = identifier(&permit.scope.operation_id)?;
        let owner = fs::metadata(data_directory)?.uid();
        let parent = data_directory.join("board-move-source");
        let folder = parent.join(mac);
        let file = folder.join(format!("{task}.json"));
        let lock = {
            let mut locks = SOURCE_LOCKS.lock().map_err(|_| invalid())?;
            locks.retain(|_, lock| lock.strong_count() != 0);
            if let Some(lock) = locks.get(&file).and_then(Weak::upgrade) {
                lock
            } else {
                let lock = Arc::new(AsyncMutex::new(()));
                locks.insert(file.clone(), Arc::downgrade(&lock));
                lock
            }
        };
        let guard = lock.try_lock_owned().map_err(|_| {
            io::Error::new(
                ErrorKind::WouldBlock,
                "A Move is already checking this ticket",
            )
        })?;
        for path in [&parent, &folder] {
            match DirBuilder::new().mode(0o700).create(path) {
                Ok(()) => File::open(path.parent().ok_or_else(invalid)?)?.sync_all()?,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.is_dir() || !private(&metadata, owner) {
                return Err(invalid());
            }
        }
        let transfer_file = folder.join(format!("{task}.code.json"));
        let transfer_missing_at_lock = fs::symlink_metadata(&transfer_file)
            .is_err_and(|error| error.kind() == ErrorKind::NotFound);
        Ok(Self {
            owner,
            file,
            transfer_file,
            unretired_file: folder.join(format!("{operation}.source-live.json")),
            folder,
            transfer_missing_at_lock,
            _guard: guard,
        })
    }

    pub(super) fn load(&self, permit: &ConfirmedMoveCode) -> io::Result<Option<SourceMovePlan>> {
        let Some(plan): Option<SourceMovePlan> = self.read(&self.file)? else {
            return Ok(None);
        };
        if plan.permit != *permit {
            return Err(io::Error::new(
                ErrorKind::WouldBlock,
                "A different Move is still pending for this ticket",
            ));
        }
        Ok(Some(plan))
    }

    pub(super) fn load_unretired(
        &self,
        permit: &ConfirmedMoveCode,
    ) -> io::Result<Option<SourceMovePlan>> {
        let Some(plan): Option<SourceMovePlan> = self.read(&self.unretired_file)? else {
            return Ok(None);
        };
        if plan.permit != *permit {
            return Err(invalid());
        }
        Ok(Some(plan))
    }

    pub(super) fn save_unretired(&self, plan: &SourceMovePlan) -> io::Result<()> {
        ticketry_settings::write_json_atomically(&self.unretired_file, plan)
            .map_err(io::Error::other)
    }

    pub(super) fn bound_transfer(
        &self,
        permit: &ConfirmedMoveCode,
    ) -> io::Result<Option<MoveCodeTransfer>> {
        let Some(bound): Option<BoundTransfer> = self.read(&self.transfer_file)? else {
            return Ok(None);
        };
        if bound.permit != *permit {
            return Err(invalid());
        }
        Ok(Some(bound.transfer))
    }

    pub(super) fn bind_transfer(
        &self,
        permit: &ConfirmedMoveCode,
        transfer: &MoveCodeTransfer,
    ) -> io::Result<()> {
        match self.bound_transfer(permit)? {
            Some(bound) if bound == *transfer => Ok(()),
            Some(_) => Err(invalid()),
            None => ticketry_settings::write_json_atomically(
                &self.transfer_file,
                &BoundTransfer {
                    permit: permit.clone(),
                    transfer: transfer.clone(),
                },
            )
            .map_err(io::Error::other),
        }
    }

    pub(super) fn release_rejected_push(
        &self,
        permit: &ConfirmedMoveCode,
        transfer: &MoveCodeTransfer,
    ) -> io::Result<()> {
        // A binding from a previous attempt can have reached receive even
        // when the current attempt's Git push was rejected.
        if self.transfer_missing_at_lock && self.bound_transfer(permit)?.as_ref() == Some(transfer)
        {
            fs::remove_file(&self.transfer_file)?;
            File::open(&self.folder)?.sync_all()?;
        }
        Ok(())
    }

    fn read<T: serde::de::DeserializeOwned>(&self, path: &Path) -> io::Result<Option<T>> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !metadata.is_file() || !private(&metadata, self.owner) || metadata.len() > MAX_PLAN_BYTES
        {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_PLAN_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_PLAN_BYTES {
            return Err(invalid());
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(io::Error::other)
    }

    pub(super) fn save(&self, plan: &SourceMovePlan) -> io::Result<()> {
        ticketry_settings::write_json_atomically(&self.file, plan).map_err(io::Error::other)
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        for path in [&self.transfer_file, &self.file] {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        File::open(&self.folder)?.sync_all()
    }
}

fn identifier(value: &str) -> io::Result<String> {
    Uuid::parse_str(value)
        .map(|uuid| uuid.simple().to_string())
        .map_err(|_| invalid())
}

fn private(metadata: &fs::Metadata, owner: u32) -> bool {
    metadata.uid() == owner && metadata.permissions().mode() & 0o077 == 0
}

fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::PermissionDenied,
        "The local Move journal cannot be verified",
    )
}

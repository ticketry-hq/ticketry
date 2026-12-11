//! The local folder continuation shared by Move and Launch.

use std::{fs, path::Path};

use sea_orm::{DatabaseConnection, EntityTrait};
use sha2::{Digest, Sha256};
use ticketry_entities::{BoardMacEntity, BoardModuleFolderPresenceEntity};

use crate::{GitPort, RepositoryLocks, compact_uuid};

use super::{MoveCodeError, git};

/// Prepare a folder selected on this Mac for a known board repository.
/// The repository address is resolved from durable board presence.
pub async fn prepare_board_module_folder(
    database: &DatabaseConnection,
    module_id: &str,
    source_mac_id: &str,
    expected_address: &str,
    directory: &Path,
    clone_repository: bool,
) -> Result<(), String> {
    let local_owner = ticketry_board_sync::captured_workspace_owner(database)
        .await
        .ok()
        .flatten()
        .ok_or("Board folder setup needs an active local board.")?;
    let source = BoardMacEntity::find_by_id(source_mac_id.to_owned())
        .one(database)
        .await
        .map_err(|_| "Could not check the repository's Board Mac. Refresh and retry.")?;
    if source.is_none() || local_owner == source_mac_id {
        return Err("Choose a repository published by another Mac on this board.".into());
    }
    for member in [local_owner.as_str(), source_mac_id] {
        if ticketry_settings::has_departed(database, member)
            .await
            .map_err(|_| "Could not verify current Board Mac membership. Retry folder setup.")?
        {
            return Err("This repository requires two Macs that still share this board.".into());
        }
    }
    let row = BoardModuleFolderPresenceEntity::find_by_id((
        source_mac_id.to_owned(),
        compact_uuid(module_id),
    ))
    .one(database)
    .await
    .map_err(|_| "Could not read the board repository. Retry folder setup.")?;
    let address = row
        .filter(|row| row.available)
        .and_then(|row| row.repository_address)
        .and_then(|address| ticketry_board_sync::board_repository_address(&address))
        .ok_or("This Module has no repository address from the selected Mac. Refresh and retry.")?;
    if address != expected_address {
        return Err(
            "The board repository changed. Reopen folder setup to review the new address.".into(),
        );
    }
    prepare(&GitPort::new(), &address, directory, clone_repository).await
}

async fn prepare(
    port: &GitPort,
    address: &str,
    directory: &Path,
    clone_repository: bool,
) -> Result<(), String> {
    if !directory.is_absolute() {
        return Err("Choose a folder on this Mac using its full path.".into());
    }
    let directory = directory
        .canonicalize()
        .ok()
        .filter(|path| path.is_dir())
        .ok_or("Choose a folder that exists on this Mac.")?;
    let _checkout = RepositoryLocks::shared().acquire(&directory).await;
    if clone_repository {
        let entries = fs::read_dir(&directory)
            .map_err(|_| "Ticketry could not read the chosen folder. Choose another folder.")?;
        if entries.count() > 0 {
            return Err(
                "Choose an empty folder to clone into, or use an existing checkout.".into(),
            );
        }
        let destination = directory
            .to_str()
            .ok_or("Choose a folder with a valid text path.")?;
        let command_directory = tempfile::tempdir()
            .map_err(|_| "Ticketry could not prepare Git. Retry folder setup.")?;
        git::transfer(
            port,
            command_directory.path(),
            &["clone", "--no-local", "--", address, destination],
            MoveCodeError::FetchFailed,
        )
        .await
        .map_err(
            |_| "Clone failed. Check that Git on this Mac can access the repository, then retry.",
        )?;
    }

    let correct_checkout = async {
        let top = git::checked(
            port,
            &directory,
            &["rev-parse", "--show-toplevel"],
            MoveCodeError::CheckoutUnavailable,
        )
        .await?;
        if Path::new(top.trimmed_stdout()) != directory {
            return Err(MoveCodeError::CheckoutUnavailable);
        }
        let expected = git::repository_identity(address).ok_or(MoveCodeError::MissingRemote)?;
        let observed = git::remote(port, &directory, false).await?;
        if observed.identity != format!("{:x}", Sha256::digest(expected.as_bytes())) {
            return Err(MoveCodeError::RepositoryMismatch);
        }
        Ok(())
    }
    .await;
    correct_checkout.map_err(|_| {
        "This folder is not a checkout of the board repository. Choose another folder or clone."
            .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn clones_only_into_an_empty_local_folder_and_checks_the_remote() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("destination");
        let bare = root.path().join("repository.git");
        fs::create_dir(&destination).unwrap();

        let git = GitPort::new();
        let answer = git
            .run(&["init", "--bare", bare.to_str().unwrap()], root.path())
            .await
            .unwrap();
        assert!(answer.succeeded);
        let address = bare.to_str().unwrap();
        prepare(&git, address, &destination, true).await.unwrap();
        prepare(&git, address, &destination, false).await.unwrap();

        let nonempty = prepare(&git, address, &destination, true).await;
        assert!(nonempty.unwrap_err().contains("empty folder"));
        let mismatch = prepare(&git, "https://example.test/other.git", &destination, false).await;
        assert!(mismatch.unwrap_err().contains("not a checkout"));
    }
}

//! An initial join replaces the receiving board only after its entire local
//! database is safely backed up. The link owns admission and peer identity.

use std::path::{Path, PathBuf};

use sea_orm::{DatabaseConnection, DbErr};
use ticketry_board_sync::JoinSnapshot;
use ticketry_settings::{
    assign_board_person_in, enable_background_for_board, local_board_actor,
    notify_background_preference_changed, set_remote_launch_preference_in, BoardActor,
    BoardPersonChoice,
};

use super::{
    board_join_backup::{back_up, discard_uncommitted},
    board_join_error::BoardJoinError,
    board_join_identity::{replace_departed_identity_in, verify_join_identity},
    board_join_quiescence::{ensure_quiescent, JoinQuiescence},
    database::begin_write,
    number_reserves::{
        accept_number_grant_in, prior_join, remember_join_backup, restore_project_counters,
        BoardNumberGrant,
    },
};

/// The joiner's chosen identity and the data received through its verified
/// peer link. The data directory is taken from this backend's composition.
pub struct JoinBoardRequest<'a> {
    pub data_directory: &'a Path,
    pub joining_mac_id: &'a str,
    pub authenticated_peer: &'a str,
    pub snapshot: &'a JoinSnapshot,
    pub numbers: &'a BoardNumberGrant,
    pub mac_name: &'a str,
    pub person: BoardPersonChoice,
    pub accepts_remote_launches: Option<bool>,
    /// The app's check for pending work owned by crates above this one.
    pub pending_work: &'a dyn JoinQuiescence,
}

pub struct JoinedBoard {
    pub local_mac: BoardActor,
    pub backup: PathBuf,
}

pub async fn join_shared_board(
    database: &DatabaseConnection,
    request: JoinBoardRequest<'_>,
) -> Result<JoinedBoard, BoardJoinError> {
    let transaction = begin_write(database).await?;
    let local_mac = request.joining_mac_id;
    let departed =
        verify_join_identity(&transaction, request.authenticated_peer, local_mac).await?;
    if let Some(filename) = prior_join(
        &transaction,
        local_mac,
        request.authenticated_peer,
        request.numbers,
    )
    .await?
    {
        let local_mac = local_board_actor(&transaction).await?.ok_or_else(|| {
            DbErr::Custom("The completed join has no Board Mac association.".into())
        })?;
        transaction.rollback().await?;
        return Ok(JoinedBoard {
            local_mac,
            backup: request.data_directory.join(filename),
        });
    }
    ensure_quiescent(&transaction, request.pending_work).await?;
    if let Some(departed) = departed {
        replace_departed_identity_in(&transaction, &departed, local_mac).await?;
    }
    ticketry_board_sync::replace_board_in(
        &transaction,
        local_mac,
        request.authenticated_peer,
        request.snapshot,
    )
    .await?;
    restore_project_counters(&transaction).await?;
    accept_number_grant_in(
        &transaction,
        local_mac,
        request.authenticated_peer,
        request.numbers,
    )
    .await?;
    ticketry_board_sync::install_in(&transaction, local_mac).await?;
    let local_mac = assign_board_person_in(&transaction, request.mac_name, request.person).await?;
    enable_background_for_board(&transaction).await?;
    if let Some(enabled) = request.accepts_remote_launches {
        set_remote_launch_preference_in(&transaction, enabled).await?;
    }
    let filename = format!(
        "board-before-join-{}.sqlite3",
        uuid::Uuid::new_v4().simple()
    );
    remember_join_backup(&transaction, request.numbers, &filename).await?;
    // The reserved writer has only staged the replacement. VACUUM INTO uses
    // another pooled connection and sees the original, committed database.
    let backup = back_up(database, request.data_directory, &filename).await?;
    if let Err(error) = transaction.commit().await {
        discard_uncommitted(database, request.numbers, backup).await;
        return Err(error.into());
    }
    notify_background_preference_changed();
    Ok(JoinedBoard { local_mac, backup })
}

//! Make a file on this Mac the board's version for one shared path.
//!
//! The pass decided from rows it read before taking the writer. A sync
//! exchange can apply a peer's version in between, so the row is read again
//! under the writer and the decision is repeated before anything is written:
//! a peer's version already on disk must never be published as a local edit.

use sea_orm::{sea_query::OnConflict, ActiveValue::Set, DatabaseConnection, EntityTrait};
use ticketry_board_sync::{retain_replaced_design_file, BoardBlobStore};
use ticketry_documents::TaskRegistryScope;
use ticketry_entities::{
    issue, BoardDesignFileActiveModel, BoardDesignFileColumn, BoardDesignFileEntity,
};
use ticketry_settings::BoardActor;

use super::file_decision::{decide, FileDecision, Recorded};

pub(super) struct LocalVersion<'a> {
    pub scope: &'a TaskRegistryScope,
    pub id: &'a str,
    pub path: &'a str,
    pub root: &'a str,
    pub directory_present: bool,
    pub digest: Option<&'a str>,
    pub bytes: Option<&'a [u8]>,
}

/// Returns whether the version was recorded.
pub(super) async fn capture(
    database: &DatabaseConnection,
    actor: &BoardActor,
    blobs: &BoardBlobStore,
    version: LocalVersion<'_>,
) -> Result<bool, String> {
    let LocalVersion {
        scope,
        id,
        path,
        root,
        directory_present,
        digest,
        bytes,
    } = version;
    let transaction = ticketry_work_management::begin_write(database)
        .await
        .map_err(|error| error.to_string())?;
    if !still_owned(&transaction, actor, scope).await? {
        return Ok(false);
    }
    let fresh = BoardDesignFileEntity::find_by_id(id)
        .one(&transaction)
        .await
        .map_err(|error| error.to_string())?;
    let recorded = fresh.as_ref().map(Recorded::from);
    if decide(recorded.as_ref(), root, directory_present, digest) != FileDecision::Capture {
        return Ok(false);
    }
    if let Some(bytes) = bytes {
        if let Err(error) = blobs.store(bytes) {
            eprintln!("Ticketry could not store shared design file {path}: {error}");
            return Ok(false);
        }
    }
    retain_replaced_design_file(&transaction, id, digest)
        .await
        .map_err(|error| error.to_string())?;
    BoardDesignFileEntity::insert(BoardDesignFileActiveModel {
        id: Set(id.to_owned()),
        task_id: Set(scope.task_id.clone()),
        relative_path: Set(path.to_owned()),
        content_digest: Set(digest.map(str::to_owned)),
        local_observed_digest: Set(digest.map(str::to_owned)),
        local_observed_root: Set(Some(root.to_owned())),
        local_declined_digest: Set(None),
    })
    .on_conflict(
        OnConflict::column(BoardDesignFileColumn::Id)
            .update_columns([
                BoardDesignFileColumn::ContentDigest,
                BoardDesignFileColumn::LocalObservedDigest,
                BoardDesignFileColumn::LocalObservedRoot,
                BoardDesignFileColumn::LocalDeclinedDigest,
            ])
            .to_owned(),
    )
    .exec(&transaction)
    .await
    .map_err(|error| error.to_string())?;
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(true)
}

/// This Mac is still the same, present Board Mac and the ticket still
/// belongs to the Module whose folder was scanned.
async fn still_owned(
    transaction: &sea_orm::DatabaseTransaction,
    actor: &BoardActor,
    scope: &TaskRegistryScope,
) -> Result<bool, String> {
    let current_actor = ticketry_settings::local_board_actor(transaction)
        .await
        .map_err(|error| error.to_string())?;
    if current_actor.as_ref().map(|owner| &owner.mac_id) != Some(&actor.mac_id)
        || ticketry_settings::has_departed(transaction, &actor.mac_id)
            .await
            .map_err(|error| error.to_string())?
    {
        return Ok(false);
    }
    let task = issue::Entity::find_by_id(&scope.task_id)
        .one(transaction)
        .await
        .map_err(|error| error.to_string())?;
    Ok(task.is_some_and(|task| {
        Some(task.project_id) == scope.project_id && task.module_id == scope.module_id
    }))
}

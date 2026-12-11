//! One reconciliation pass over every ticket with a configured Module folder.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::{DocumentsService, TaskRegistryScope};
use ticketry_entities::issue;
use ticketry_settings::BoardActor;

use super::{local_files::tracked_files, materialization::directory_chain_is_local, pass_lock};

/// What every ticket in one pass shares.
pub(super) struct Pass<'a> {
    pub database: &'a DatabaseConnection,
    pub documents: &'a DocumentsService,
    pub blobs: &'a BoardBlobStore,
    pub actor: BoardActor,
}

/// A Module folder on this Mac and the files Git tracks under its `spec`.
pub(super) struct ModuleFolder {
    pub folder: PathBuf,
    pub tracked: BTreeSet<PathBuf>,
}

/// Call before a sync exchange to capture offline edits, and after content
/// arrives to install pending versions through the existing document
/// registry. Passes for one Board Mac never overlap.
pub async fn reconcile_board_design_files(
    database: &DatabaseConnection,
    documents: &DocumentsService,
    blobs: &BoardBlobStore,
) -> Result<(), String> {
    let Some(actor) = ticketry_settings::local_board_actor(database)
        .await
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };
    let _pass = pass_lock::hold(&actor.mac_id).await;
    if ticketry_settings::has_departed(database, &actor.mac_id)
        .await
        .map_err(|error| error.to_string())?
    {
        return Ok(());
    }
    let tasks = issue::Entity::find()
        .filter(issue::Column::Type.eq("task"))
        .filter(issue::Column::ModuleId.is_not_null())
        .all(database)
        .await
        .map_err(|error| error.to_string())?;
    let pass = Pass {
        database,
        documents,
        blobs,
        actor,
    };
    let mut modules = BTreeMap::new();
    for task in tasks {
        let Some(module) = task.module_id else {
            continue;
        };
        if !modules.contains_key(&module) {
            modules.insert(module.clone(), module_folder(database, &module).await);
        }
        let Some(folder) = modules.get(&module).and_then(Option::as_ref) else {
            continue;
        };
        let scope = TaskRegistryScope {
            task_id: task.id,
            project_id: Some(task.project_id),
            module_id: Some(module),
        };
        let Some(root) = documents.board_task_root(&scope).await else {
            continue;
        };
        if !root.starts_with(folder.folder.join("spec"))
            || !directory_chain_is_local(&folder.folder, &root)
        {
            continue;
        }
        super::ticket_files::reconcile_ticket(&pass, folder, scope, &root).await?;
    }
    Ok(())
}

async fn module_folder(database: &DatabaseConnection, module: &str) -> Option<ModuleFolder> {
    let folder = ticketry_work_management::resolved_folder(database, module)
        .await?
        .canonicalize()
        .ok()?;
    let tracked = tracked_files(&folder).await?;
    Some(ModuleFolder { folder, tracked })
}

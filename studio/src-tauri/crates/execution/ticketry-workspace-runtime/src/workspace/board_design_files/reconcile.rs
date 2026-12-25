//! One reconciliation pass over every ticket with a configured Module folder.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect};
use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::{DocumentsService, ModuleTaskRoots, TaskRegistryScope};
use ticketry_entities::{issue, BoardDesignFileColumn, BoardDesignFileEntity};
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
#[derive(Clone)]
pub(super) struct ModuleFolder {
    pub folder: Arc<Path>,
    pub tracked: Arc<BTreeSet<PathBuf>>,
}

/// Call before a sync exchange to capture offline edits, and after content
/// arrives to install pending versions through the existing document
/// registry. Passes for one Board Mac never overlap.
///
/// A pass runs every few seconds over the whole board, so what a Module's
/// tickets share is resolved once, and a ticket with neither shared files nor
/// a directory costs no query.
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
    let shared_tickets = tickets_with_shared_files(database).await?;
    let pass = Pass {
        database,
        documents,
        blobs,
        actor,
    };
    let mut modules = BTreeMap::new();
    let mut tracked = TrackedFolders::default();
    for task in tasks {
        let Some(module) = task.module_id.clone() else {
            continue;
        };
        if !modules.contains_key(&module) {
            let roots = ModuleTaskRoots::resolve(database, &module).await;
            modules.insert(module.clone(), roots);
        }
        let Some(roots) = modules.get(&module).and_then(Option::as_ref) else {
            continue;
        };
        let Some(root) = roots.task_root(&task) else {
            continue;
        };
        if !shared_tickets.contains(&task.id) && !root.is_dir() {
            continue;
        }
        if !directory_chain_is_local(roots.folder(), &root) {
            continue;
        }
        let Some(folder) = tracked.folder(roots.folder()).await else {
            continue;
        };
        let scope = TaskRegistryScope {
            task_id: task.id,
            project_id: Some(task.project_id),
            module_id: Some(module),
        };
        super::ticket_files::reconcile_ticket(&pass, &folder, scope, &root).await?;
    }
    Ok(())
}

async fn tickets_with_shared_files(
    database: &DatabaseConnection,
) -> Result<HashSet<String>, String> {
    Ok(BoardDesignFileEntity::find()
        .select_only()
        .column(BoardDesignFileColumn::TaskId)
        .distinct()
        .into_tuple::<String>()
        .all(database)
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .collect())
}

/// Several Modules often share one checkout, whose tracked files are listed
/// once per pass.
#[derive(Default)]
struct TrackedFolders(BTreeMap<PathBuf, Option<ModuleFolder>>);

impl TrackedFolders {
    async fn folder(&mut self, folder: &Path) -> Option<ModuleFolder> {
        if !self.0.contains_key(folder) {
            let listed = tracked_files(folder).await.map(|tracked| ModuleFolder {
                folder: folder.into(),
                tracked: tracked.into(),
            });
            self.0.insert(folder.to_owned(), listed);
        }
        self.0.get(folder).cloned().flatten()
    }
}

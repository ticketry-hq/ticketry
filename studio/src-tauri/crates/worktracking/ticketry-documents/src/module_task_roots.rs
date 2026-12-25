//! Where every task of one module keeps its design files on this Mac.
//!
//! The module's folder, identity and existing directories are resolved once,
//! so a pass over a whole board costs one lookup per module, not per task.

use std::path::{Path, PathBuf};

use sea_orm::{DatabaseConnection, EntityTrait};
use ticketry_entities::issue;

use super::design_directory::{ModuleIdentity, TaskIdentity};
use super::identity::{canonical_uuid, compact_uuid};
use super::module_design_directories::ModuleDesignDirectories;

pub struct ModuleTaskRoots {
    folder: PathBuf,
    project_id: String,
    directories: ModuleDesignDirectories,
}

impl ModuleTaskRoots {
    /// `None` when the module is unknown, unlinked, or its folder is missing.
    pub async fn resolve(database: &DatabaseConnection, module_id: &str) -> Option<Self> {
        let folder = ticketry_work_management::resolved_folder(database, module_id).await?;
        // A ticket's subdirectory may not exist until its first replicated
        // file arrives, so only the existing module folder is normalized.
        let folder = folder.canonicalize().unwrap_or(folder);
        let row = issue::Entity::find_by_id(compact_uuid(module_id))
            .one(database)
            .await
            .ok()
            .flatten()?;
        let module = ModuleIdentity {
            id: canonical_uuid(&row.id),
            name: row.name,
        };
        Some(Self {
            directories: ModuleDesignDirectories::read(&folder, &module),
            project_id: row.project_id,
            folder,
        })
    }

    /// The module's linked folder, with symlinks resolved.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The task's design root, whose directories below the module folder stay
    /// lexical and may not exist yet. Callers check each component before
    /// reading or writing under it. A task from another project resolves to
    /// nothing rather than to a directory in someone else's folder.
    pub fn task_root(&self, task: &issue::Model) -> Option<PathBuf> {
        if task.project_id != self.project_id {
            return None;
        }
        let task = TaskIdentity {
            id: canonical_uuid(&task.id),
            name: task.name.clone(),
            sequence_id: task.sequence_id.clone(),
        };
        Some(self.folder.join(self.directories.task_dir(&task)))
    }
}

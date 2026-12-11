//! Everything a creation needs, derived from one Work Item identity.
//!
//! Studio submits a Work Item and an operation identity. The owning top-level
//! Work Item, its module, its project, its ticket sequence, the repository
//! that encloses the module's configured folder, the task branch, and the
//! checkout path are all resolved here from trusted data. Nothing a caller
//! sends becomes a path, a branch, or a repository.
//!
//! The same derivation runs twice in an operation's life: once when Studio
//! asks, and once when startup reconciliation re-resolves the subject from the
//! journal. Both paths therefore land in this module, which is why it takes
//! only identities and returns only derived facts.

use std::path::PathBuf;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::worktree::status::owner::{self, WorktreeOwner};
use crate::worktree::status::repository::{self, RepositoryResolution};
use crate::worktree::status::GitPort;
use ticketry_entities::{issue, project};

use super::error::WorktreeCreateError;
use super::naming;

/// The derived identity of one task checkout.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatePlan {
    pub owner: WorktreeOwner,
    pub ephemeral: bool,
    pub base_checkout: PathBuf,
    /// The canonical toplevel of the repository that will host the checkout.
    pub repository: PathBuf,
    /// A stable, path-free identity for that repository. The journal never
    /// stores an absolute path, so this is what a later pass compares against.
    pub repository_digest: String,
    pub checkout_name: String,
    pub branch: String,
    pub checkout: PathBuf,
    pub ticket_seq: Option<i32>,
    pub project_id: Option<String>,
    pub workspace_slug: Option<String>,
}

/// Either the derivation succeeded, or nothing could enclose the Work Item —
/// which is ordinary data rather than a failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlanResolution {
    Plan(Box<CreatePlan>),
    NoRepository(&'static str),
}

pub async fn derive(
    work_items: &DatabaseConnection,
    git: &GitPort,
    requested_task_id: &str,
) -> Result<PlanResolution, WorktreeCreateError> {
    let owner = owner::resolve_mutation(work_items, requested_task_id).await?;
    let repository = match repository::resolve(work_items, git, owner.module_id.as_deref()).await? {
        RepositoryResolution::Repository(repository) => repository,
        RepositoryResolution::NoRepository(reason) => {
            return Ok(PlanResolution::NoRepository(reason))
        }
    };
    Ok(PlanResolution::Plan(Box::new(
        for_owner(work_items, owner, repository).await?,
    )))
}

/// The derivation from an already-resolved owner and repository. Reconciliation
/// enters here, because it re-resolves the repository from the journalled
/// module rather than from the caller.
pub async fn for_owner(
    work_items: &DatabaseConnection,
    owner: WorktreeOwner,
    repository: PathBuf,
) -> Result<CreatePlan, WorktreeCreateError> {
    let top_level = issue::Entity::find_by_id(owner.top_level_row_id())
        .filter(issue::Column::IsArchived.eq(false))
        .one(work_items)
        .await?
        .ok_or_else(WorktreeCreateError::work_item_not_found)?;

    let checkout_name =
        naming::checkout_name(Some(&top_level.sequence_id), &naming::slug(&top_level.name));
    let branch = naming::branch_name(&checkout_name);
    let checkout = naming::checkout_path(&repository, &checkout_name);
    Ok(CreatePlan {
        ephemeral: false,
        base_checkout: repository.clone(),
        repository_digest: super::identity::repository_digest(&repository),
        repository,
        checkout_name,
        branch,
        checkout,
        ticket_seq: top_level.sequence_id.as_i32(),
        project_id: Some(top_level.project_id.clone()),
        workspace_slug: project_slug(work_items, &top_level.project_id).await?,
        owner,
    })
}

/// The owning project's slug, recorded on the worktree row as metadata under
/// its legacy `workspace_slug` column name. Workspace is gone, so the
/// installation project is the only slug a checkout can belong to. It is
/// derived from the Work Item graph, never from a caller and never from local
/// configuration.
async fn project_slug(
    work_items: &DatabaseConnection,
    project_id: &str,
) -> Result<Option<String>, WorktreeCreateError> {
    Ok(project::Entity::find_by_id(project_id.to_owned())
        .one(work_items)
        .await?
        .map(|row| row.slug)
        .filter(|slug| !slug.is_empty()))
}

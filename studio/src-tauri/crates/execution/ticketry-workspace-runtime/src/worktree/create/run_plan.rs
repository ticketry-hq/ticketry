//! Claim-time child ownership and the checkout its run branches from.
use std::path::PathBuf;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::{issue, worktree};

use super::error::WorktreeCreateError;
use super::plan::{self, CreatePlan, PlanResolution};
use crate::worktree::status::identity::compact_uuid;
use crate::worktree::status::owner::{self, WorktreeOwner};
use crate::worktree::status::repository::{self, RepositoryResolution};
use crate::worktree::status::GitPort;

pub(super) async fn derive(
    database: &DatabaseConnection,
    git: &GitPort,
    child: &str,
) -> Result<PlanResolution, WorktreeCreateError> {
    let owner = owner::resolve_launch(database, child).await?;
    let repository = match repository::resolve(database, git, owner.module_id.as_deref()).await? {
        RepositoryResolution::Repository(repository) => repository,
        RepositoryResolution::NoRepository(reason) => {
            return Ok(PlanResolution::NoRepository(reason))
        }
    };
    Ok(PlanResolution::Plan(Box::new(
        for_child(database, owner, repository, child).await?,
    )))
}

pub(super) async fn for_child(
    database: &DatabaseConnection,
    mut owner: WorktreeOwner,
    repository: PathBuf,
    child: &str,
) -> Result<CreatePlan, WorktreeCreateError> {
    let row = issue::Entity::find_by_id(compact_uuid(child))
        .filter(issue::Column::IsArchived.eq(false))
        .one(database)
        .await?
        .ok_or_else(WorktreeCreateError::work_item_not_found)?;
    let mut base_checkout = repository.clone();
    if let Some(parent) = row.parent_id.as_deref() {
        if let Some(parent_row) = issue::Entity::find_by_id(parent.to_owned())
            .one(database)
            .await?
        {
            if parent_row.r#type != "module" {
                let ancestor = owner::resolve_launch(database, parent).await?;
                if let Some(worktree) = worktree::Entity::find()
                    .filter(worktree::Column::TaskId.eq(ancestor.top_level_row_id()))
                    .filter(worktree::Column::Status.is_in(["active", "conflict"]))
                    .one(database)
                    .await?
                {
                    let checkout = PathBuf::from(worktree.path);
                    if checkout.is_dir() {
                        base_checkout = checkout;
                    }
                }
            }
        }
    }
    owner.top_level_task_id = owner.requested_task_id.clone();
    owner.is_shared = false;
    let mut plan = plan::for_owner(database, owner, repository).await?;
    plan.ephemeral = true;
    plan.base_checkout = base_checkout;
    Ok(plan)
}

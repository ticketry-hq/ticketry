//! Which Work Item actually owns the checkout.
//!
//! The nearest Work Item with a worktree record owns the checkout and its
//! descendants share it. Without a record, ownership falls back to the
//! top-level Work Item. The owner is derived from the Work Item graph rather
//! than from anything the caller submits: Studio supplies an identity, not a parent, module, or
//! ticket number to trust.
//!
//! A module is a container, never an owner. Ancestry therefore stops at the
//! first module; a module record is never considered for ownership.

use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect};

use ticketry_entities::{issue, worktree};

use super::error::WorktreeStatusError;
use super::identity::{canonical_uuid, compact_uuid};

/// Bound traversal so a corrupted parent cycle cannot walk forever.
const MAX_ANCESTRY_HOPS: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorktreeOwner {
    /// The Work Item the caller asked about, in public form.
    pub requested_task_id: String,
    /// The nearest owner, in public form. The field name preserves the public
    /// contract established when only top-level Work Items owned worktrees.
    pub top_level_task_id: String,
    /// The owning module, in public form, when the graph records one.
    pub module_id: Option<String>,
    /// True when the caller asked about a Work Item that shares an ancestor's
    /// worktree rather than owning one.
    pub is_shared: bool,
}

impl WorktreeOwner {
    pub fn top_level_row_id(&self) -> String {
        compact_uuid(&self.top_level_task_id)
    }
}

/// Generic over the connection so a settlement can re-read the owner inside
/// its own transaction.
pub async fn resolve(
    database: &impl ConnectionTrait,
    requested_task_id: &str,
) -> Result<WorktreeOwner, WorktreeStatusError> {
    resolve_with_policy(database, requested_task_id, false).await
}

/// Resolve launch ownership using only usable checkout records. Integrated
/// records remain status owners but launches continue to an ancestor checkout.
pub async fn resolve_launch(
    database: &impl ConnectionTrait,
    requested_task_id: &str,
) -> Result<WorktreeOwner, WorktreeStatusError> {
    resolve_with_policy(database, requested_task_id, true).await
}

/// A mutation must never reinterpret a retained Core checkout as permission
/// to modify an ordinary ancestor checkout in Pocock.
pub(crate) async fn resolve_mutation(
    database: &impl ConnectionTrait,
    requested_task_id: &str,
) -> Result<WorktreeOwner, WorktreeStatusError> {
    if !crate::worktree::edition_policy::run_worktrees_enabled() {
        let mut current = active_issue(database, requested_task_id).await?;
        for _ in 0..MAX_ANCESTRY_HOPS {
            let Some(row) = current else { break };
            if row.r#type == "module" {
                break;
            }
            if let Some(indexed) = worktree::Entity::find()
                .filter(worktree::Column::TaskId.eq(&row.id))
                .one(database)
                .await?
            {
                if indexed.ephemeral {
                    return Err(WorktreeStatusError::work_item_invalid(
                        "This run worktree is preserved for the Core edition.",
                    ));
                }
                break;
            }
            let Some(parent) = row.parent_id else { break };
            current = active_issue(database, &parent).await?;
        }
    }
    resolve(database, requested_task_id).await
}

async fn resolve_with_policy(
    database: &impl ConnectionTrait,
    requested_task_id: &str,
    launching: bool,
) -> Result<WorktreeOwner, WorktreeStatusError> {
    let requested = active_issue(database, requested_task_id)
        .await?
        .ok_or_else(WorktreeStatusError::work_item_not_found)?;
    if requested.r#type == "module" {
        return Err(WorktreeStatusError::work_item_invalid(
            "A module cannot own a worktree.",
        ));
    }

    let mut ancestor = requested.clone();
    let mut nearest_owner = None;
    let mut module_id = requested.module_id.clone();
    for _ in 0..MAX_ANCESTRY_HOPS {
        if nearest_owner.is_none() {
            let state = worktree::Entity::find()
                .select_only()
                .column(worktree::Column::Status)
                .filter(worktree::Column::TaskId.eq(ancestor.id.clone()))
                .filter(crate::worktree::edition_policy::visible_rows())
                .into_tuple::<String>()
                .one(database)
                .await?;
            if state
                .as_deref()
                .is_some_and(|state| !launching || matches!(state, "active" | "conflict"))
            {
                nearest_owner = Some(ancestor.clone());
            }
        }
        let Some(parent_id) = ancestor.parent_id.clone() else {
            break;
        };
        let Some(parent) = active_issue(database, &parent_id).await? else {
            break;
        };
        if parent.r#type == "module" {
            module_id.get_or_insert(parent.id.clone());
            break;
        }
        module_id = module_id.or_else(|| parent.module_id.clone());
        ancestor = parent;
    }

    let owner = nearest_owner.unwrap_or(ancestor);
    Ok(WorktreeOwner {
        requested_task_id: canonical_uuid(&requested.id),
        top_level_task_id: canonical_uuid(&owner.id),
        module_id: module_id.as_deref().map(canonical_uuid),
        is_shared: owner.id != requested.id,
    })
}

async fn active_issue(
    database: &impl ConnectionTrait,
    identity: &str,
) -> Result<Option<issue::Model>, WorktreeStatusError> {
    Ok(issue::Entity::find_by_id(compact_uuid(identity))
        .filter(issue::Column::IsArchived.eq(false))
        .one(database)
        .await?)
}

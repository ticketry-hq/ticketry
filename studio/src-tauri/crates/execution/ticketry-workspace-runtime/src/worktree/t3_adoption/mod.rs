//! Explicit local adoption of an existing registered checkout.
//!
//! The user confirmation is the provenance. Git proves the checkout and
//! branch identity, while Ticketry commits just the index and its receipt.

mod checkout;
mod unlink;

#[cfg(test)]
mod test_fixture;
#[cfg(test)]
mod tests;

use std::path::Path;

use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use serde_json::json;
use ticketry_entities::{module_link, worktree};

use crate::worktree::{
    create::{identity, plan, settlement},
    index::checkout_indexed,
    status::{identity::compact_uuid, owner},
};
use crate::{
    WorkspaceOperationError, WorkspaceOperationIntent, WorkspaceOperationKind, WorktreeCreateError,
    WorktreeCreateErrorCode, WorktreeOperations, WorktreeStatusView,
};

pub use self::checkout::T3WorktreePreview;
use self::checkout::{canonical_checkout, Destination};

impl WorktreeOperations {
    /// Inspect the exact secondary worktree a user selected for adoption.
    pub async fn preview_t3_adoption(
        &self,
        task_id: &str,
        checkout: &Path,
    ) -> Result<T3WorktreePreview, WorktreeCreateError> {
        let status = self.status_service();
        let destination = Destination::resolve(status, task_id).await?;
        let _lock = status
            .repository_locks()
            .acquire(&destination.repository)
            .await;
        verify_destination(self, task_id, &destination).await?;
        let preview = destination.inspect(status.git(), checkout).await?;
        check_unowned(
            status.work_items(),
            &destination.owner.top_level_row_id(),
            Path::new(&preview.checkout_path),
        )
        .await?;
        Ok(preview)
    }

    /// Record the user's confirmed local association with this checkout.
    pub async fn adopt_t3_worktree(
        &self,
        task_id: &str,
        checkout: &Path,
        expected: &T3WorktreePreview,
        operation_id: &str,
    ) -> Result<WorktreeStatusView, WorktreeCreateError> {
        let expected_path = Path::new(&expected.checkout_path);
        if !expected_path.is_absolute()
            || (checkout != expected_path && canonical_checkout(checkout)? != expected_path)
        {
            return Err(refused(
                "The selected checkout differs from the adoption preview.",
            ));
        }
        let status = self.status_service();
        let create = self.create();
        let journal = create.journal();
        let task_row_id = compact_uuid(task_id);
        let intent = WorkspaceOperationIntent {
            operation_id: operation_id.to_owned(),
            kind: WorkspaceOperationKind::WorktreeCreate,
            intent_version: identity::INTENT_VERSION,
            resource_key: identity::resource_key(&task_row_id),
            payload: json!({
                "action": "adopt_t3",
                "taskId": task_row_id,
                "checkoutDigest": identity::repository_digest(expected_path),
                "branch": expected.branch,
                "head": expected.head,
            }),
        };
        if journal.replay_local(&intent).await? {
            return Ok(status.status(task_id).await?);
        }

        let destination = Destination::resolve(status, task_id).await?;
        let lock = status
            .repository_locks()
            .acquire(&destination.repository)
            .await;
        if journal.replay_local(&intent).await? {
            drop(lock);
            return Ok(status.status(task_id).await?);
        }
        verify_destination(self, task_id, &destination).await?;
        let observed = destination.inspect(status.git(), checkout).await?;
        if &observed != expected {
            return Err(refused("The checkout changed after the adoption preview."));
        }
        check_unowned(status.work_items(), &task_row_id, expected_path).await?;

        let mut plan = plan::for_owner(
            status.work_items(),
            destination.owner.clone(),
            destination.repository.clone(),
        )
        .await?;
        plan.checkout = expected_path.to_owned();
        plan.branch = observed.branch;
        let (base_ref, base_commit) = destination.base(status.git(), &observed.head).await?;
        let settled = settlement::SettledWorktree {
            worktree_id: uuid::Uuid::new_v4().simple().to_string(),
            base_ref,
            base_commit,
            adopted: true,
        };
        let events = create.events().cloned();
        let result = json!({
            "worktreeId": settled.worktree_id,
            "taskId": task_row_id,
            "branch": plan.branch,
            "head": observed.head,
            "baseRef": settled.base_ref,
            "baseCommit": settled.base_commit,
            "adopted": settled.adopted,
            "origin": "t3",
        });
        let evidence = json!({"confirmedLocalAdoption": true});
        let written = journal
            .apply_local(intent, result, evidence, |transaction| {
                Box::pin(async move {
                    let current = owner::resolve_mutation(transaction, &task_row_id)
                        .await
                        .map_err(settlement_failure)?;
                    let linked = module_link::Entity::find()
                        .filter(
                            module_link::Column::ModuleId.eq(current
                                .module_id
                                .as_deref()
                                .map(compact_uuid)
                                .unwrap_or_default()),
                        )
                        .one(transaction)
                        .await?;
                    if current != destination.owner
                        || !linked
                            .is_some_and(|link| Path::new(&link.path) == destination.module_folder)
                    {
                        return Err(WorkspaceOperationError::settlement(
                            "The owning ticket or module folder changed during adoption.",
                        ));
                    }
                    check_ticket_unowned(transaction, &task_row_id)
                        .await
                        .map_err(settlement_failure)?;
                    let scope = fact_scope(transaction, &task_row_id).await?;
                    settlement::insert_row(transaction, &plan, &settled)
                        .await
                        .map_err(settlement_failure)?;
                    settlement::append_fact(
                        events.as_ref(),
                        transaction,
                        Some(&scope),
                        &plan,
                        &settled,
                    )
                    .await
                    .map_err(settlement_failure)
                })
            })
            .await?;
        if let Some(events) = create.events().filter(|_| written) {
            events.wake_committed();
        }
        drop(lock);
        Ok(status.status(task_id).await?)
    }
}

async fn verify_destination(
    operations: &WorktreeOperations,
    task_id: &str,
    expected: &Destination,
) -> Result<(), WorktreeCreateError> {
    if Destination::resolve(operations.status_service(), task_id).await? != *expected {
        return Err(refused("The owning ticket or module folder changed."));
    }
    Ok(())
}

async fn check_unowned(
    database: &impl ConnectionTrait,
    task_row_id: &str,
    checkout: &Path,
) -> Result<(), WorktreeCreateError> {
    check_ticket_unowned(database, task_row_id).await?;
    if checkout_indexed(database, checkout).await? {
        return Err(refused(
            "This checkout is already linked to a Ticketry work item.",
        ));
    }
    Ok(())
}

async fn check_ticket_unowned(
    database: &impl ConnectionTrait,
    task_row_id: &str,
) -> Result<(), WorktreeCreateError> {
    if worktree::Entity::find()
        .filter(worktree::Column::TaskId.eq(task_row_id))
        .one(database)
        .await?
        .is_some()
    {
        return Err(refused("This ticket already has a linked worktree."));
    }
    Ok(())
}

fn refused(message: &str) -> WorktreeCreateError {
    WorktreeCreateError::new(WorktreeCreateErrorCode::ExternalConflict, message)
}

fn settlement_failure(error: impl std::fmt::Display) -> WorkspaceOperationError {
    WorkspaceOperationError::settlement(error.to_string())
}

async fn fact_scope(
    transaction: &impl ConnectionTrait,
    task_id: &str,
) -> Result<crate::worktree::facts::WorktreeFactScope, WorkspaceOperationError> {
    crate::worktree::facts::resolve_scope(transaction, task_id)
        .await
        .ok_or_else(|| {
            WorkspaceOperationError::settlement("The owning ticket's project is unavailable.")
        })
}

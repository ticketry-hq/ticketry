use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect};
use serde_json::json;
use ticketry_entities::{stage_pipeline_run, worktree};

use crate::worktree::{
    create::identity::resource_key,
    discard::{integrated_occupancy, plan::DiscardPlan, settlement},
    facts::{self, WorktreeChange, WorktreeFact},
    provenance::adopted_from_t3,
    status::{identity::compact_uuid, owner, registry},
};
use crate::{
    WorkspaceOperationError, WorkspaceOperationIntent, WorkspaceOperationJournal,
    WorkspaceOperationKind, WorktreeDiscardError, WorktreeDiscardErrorCode, WorktreeOperations,
    WorktreeStatusView,
};

use super::{fact_scope, settlement_failure};

const ACTION: &str = "unlink_t3";

impl WorktreeOperations {
    /// Remove Ticketry's link to a confirmed T3 adoption while preserving Git.
    pub async fn unlink_t3_worktree(
        &self,
        task_id: &str,
        operation_id: &str,
    ) -> Result<WorktreeStatusView, WorktreeDiscardError> {
        let status = self.status_service();
        let create = self.create();
        let journal = create.journal();
        let task_row_id = compact_uuid(task_id);
        if replayed(journal, operation_id, &task_row_id).await? {
            return Ok(status.status(task_id).await?);
        }
        let owner = owner::resolve_mutation(status.work_items(), task_id).await?;
        if owner.is_shared {
            return Err(ineligible(
                "Unlink the checkout from the worktree-owning ticket.",
            ));
        }
        let row = worktree::Entity::find()
            .filter(worktree::Column::TaskId.eq(&task_row_id))
            .one(status.work_items())
            .await?;
        let Some(row) = row else {
            // An exact concurrent unlink may have committed since the first lookup.
            if replayed(journal, operation_id, &task_row_id).await? {
                return Ok(status.status(task_id).await?);
            }
            return Err(ineligible("This ticket has no adopted checkout to unlink."));
        };

        let plan = DiscardPlan::for_row(&row);
        let lock = status.repository_locks().acquire(&plan.repository).await;
        if replayed(journal, operation_id, &task_row_id).await? {
            drop(lock);
            return Ok(status.status(task_id).await?);
        }
        let events = create.events().cloned();
        let intent = unlink_intent(operation_id, &task_row_id, &row.id);
        let result = json!({"taskId": task_row_id, "worktreeId": row.id, "unlinked": true});
        let written = journal
            .apply_local(intent, result, json!({}), |transaction| {
                Box::pin(async move {
                    let current = owner::resolve_mutation(transaction, &task_row_id)
                        .await
                        .map_err(settlement_failure)?;
                    let indexed = worktree::Entity::find_by_id(&row.id).one(transaction).await?;
                    if current != owner || indexed.as_ref() != Some(&row) {
                        return Err(WorkspaceOperationError::settlement(
                            "The indexed checkout changed before it could be unlinked.",
                        ));
                    }
                    if !adopted_from_t3(transaction, &row).await? {
                        return Err(WorkspaceOperationError::invalid(
                            "Only a checkout with a confirmed adoption can be unlinked.",
                        ));
                    }
                    if occupied(transaction, &plan).await? {
                        return Err(WorkspaceOperationError::invalid(
                            "End the active Ticketry run, terminal, or pipeline before unlinking this checkout.",
                        ));
                    }
                    let scope = fact_scope(transaction, &task_row_id).await?;
                    settlement::delete_row(transaction, &plan, false)
                        .await
                        .map_err(settlement_failure)?;
                    facts::record_worktree(
                        events.as_ref(),
                        transaction,
                        &scope,
                        WorktreeFact {
                            worktree_id: &row.id,
                            change: WorktreeChange::Unlinked,
                            branch: Some(&row.branch),
                            base_branch: Some(&row.base_branch),
                            state: None,
                            ephemeral: false,
                            adopted: true,
                        },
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

async fn occupied(
    database: &impl ConnectionTrait,
    plan: &DiscardPlan,
) -> Result<bool, WorkspaceOperationError> {
    if integrated_occupancy::occupied(database, plan)
        .await
        .map_err(settlement_failure)?
    {
        return Ok(true);
    }
    let pipelines = stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::Status.is_in(["running", "held"]))
        .select_only()
        .column(stage_pipeline_run::Column::CheckoutPath)
        .into_tuple::<String>()
        .all(database)
        .await?;
    Ok(pipelines
        .iter()
        .any(|path| registry::same_path(path, &plan.checkout)))
}

fn unlink_intent(operation_id: &str, task_id: &str, worktree_id: &str) -> WorkspaceOperationIntent {
    WorkspaceOperationIntent {
        operation_id: operation_id.to_owned(),
        kind: WorkspaceOperationKind::WorktreeDiscard,
        intent_version: 2,
        resource_key: resource_key(task_id),
        payload: json!({"action": ACTION, "taskId": task_id, "worktreeId": worktree_id}),
    }
}

async fn replayed(
    journal: &WorkspaceOperationJournal,
    operation_id: &str,
    task_id: &str,
) -> Result<bool, WorktreeDiscardError> {
    let Some(record) = journal.find(operation_id).await? else {
        return Ok(false);
    };
    let payload = record.intent_payload().unwrap_or_default();
    let worktree_id = payload["worktreeId"].as_str().unwrap_or_default();
    if payload["action"] != ACTION || payload["taskId"] != task_id || worktree_id.is_empty() {
        return Err(WorktreeDiscardError::new(
            WorktreeDiscardErrorCode::OperationReplayMismatch,
            "The Workspace Operation identity is already durable under different intent.",
        ));
    }
    Ok(journal
        .replay_local(&unlink_intent(operation_id, task_id, worktree_id))
        .await?)
}

fn ineligible(message: &str) -> WorktreeDiscardError {
    WorktreeDiscardError::new(WorktreeDiscardErrorCode::OperationInvalid, message)
}

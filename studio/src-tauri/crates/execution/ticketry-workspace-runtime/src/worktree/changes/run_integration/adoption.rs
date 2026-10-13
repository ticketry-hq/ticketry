//! Retain immutable evidence even when the verified tip already landed.
use super::super::merge_identity::{self, MergeIntent, RUN_REF_ONLY_CHECKOUT};
use super::{RunWorktreeIntegrationService, VerifiedRunWorktree, WorktreeChangesError};
use crate::{
    workspace::operations::{WorkspaceOperationJournal, WorkspaceOperationOutcome},
    worktree::create,
};
use serde_json::json;
use std::path::Path;
use ticketry_entities::worktree;

impl RunWorktreeIntegrationService {
    pub(super) async fn record_already_landed(
        &self,
        operation_id: &str,
        row: &worktree::Model,
        repo: &Path,
        verified: &VerifiedRunWorktree,
    ) -> Result<(), WorktreeChangesError> {
        let intent = MergeIntent {
            worktree_id: row.id.clone(),
            task_id: row.task_id.clone(),
            repository_digest: create::identity::repository_digest(repo),
            source_branch: row.branch.clone(),
            source_commit: verified.child_tip.clone(),
            destination_branch: row.base_branch.clone(),
            destination_commit: verified.base_tip.clone(),
            destination_checkout_identity: RUN_REF_ONLY_CHECKOUT.into(),
            action: "fast_forward".into(),
        };
        let journal = WorkspaceOperationJournal::new(self.status.work_items().clone());
        let prepared = journal
            .prepare(merge_identity::intent(operation_id, &intent))
            .await
            .map_err(WorktreeChangesError::merge_operation)?;
        if prepared.operation.state == "applied" {
            return Ok(());
        }
        let owner = format!("run-adoption-{}", uuid::Uuid::new_v4().simple());
        journal
            .claim(operation_id, &owner, 120)
            .await
            .map_err(WorktreeChangesError::merge_operation)?;
        journal.settle(operation_id, &owner, WorkspaceOperationOutcome::Applied {
            result: json!({"outcome": "already_landed"}),
            evidence: json!({"sourceCommit": verified.child_tip, "destinationBranch": row.base_branch}),
        }).await.map_err(WorktreeChangesError::merge_operation)?;
        Ok(())
    }

    pub(super) async fn assert_recorded_integration(
        &self,
        operation_id: &str,
        row: &worktree::Model,
        repo: &Path,
        verified: &VerifiedRunWorktree,
    ) -> Result<(), WorktreeChangesError> {
        let journal = WorkspaceOperationJournal::new(self.status.work_items().clone());
        let operation = journal
            .find(operation_id)
            .await
            .map_err(WorktreeChangesError::merge_operation)?;
        let proven = operation
            .as_ref()
            .filter(|operation| operation.state == "applied")
            .and_then(|operation| operation.intent_payload())
            .as_ref()
            .and_then(MergeIntent::decode)
            .is_some_and(|intent| {
                intent.worktree_id == row.id
                    && intent.task_id == row.task_id
                    && intent.repository_digest == create::identity::repository_digest(repo)
                    && intent.source_branch == row.branch
                    && intent.destination_branch == row.base_branch
                    && intent.source_commit == verified.child_tip
                    && intent.destination_commit == verified.base_tip
            });
        if proven {
            Ok(())
        } else {
            Err(WorktreeChangesError::merge_blocked(
                "run_worktree_recovery_uncertain",
                "The integrated checkout does not match immutable integration evidence.",
            ))
        }
    }
}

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
    pub(super) async fn land_ref_locked(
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
        let owner = format!("run-integration-{}", uuid::Uuid::new_v4().simple());
        journal
            .claim(operation_id, &owner, 120)
            .await
            .map_err(WorktreeChangesError::merge_operation)?;
        let reference = format!("refs/heads/{}", row.base_branch);
        let output = self
            .status
            .git()
            .run(
                &[
                    "update-ref",
                    &reference,
                    &verified.child_tip,
                    &verified.base_tip,
                ],
                repo,
            )
            .await?;
        if !output.succeeded {
            let error = super::verification::failure(
                "run_worktree_base_advanced",
                "the base advanced during your turn",
                &output,
            );
            journal
                .settle(
                    operation_id,
                    &owner,
                    WorkspaceOperationOutcome::Failed {
                        code: "run_worktree_base_advanced".into(),
                        message: error.to_string(),
                        retryable: false,
                        cleanup_confirmed: true,
                    },
                )
                .await
                .map_err(WorktreeChangesError::merge_operation)?;
            return Err(error);
        }
        journal.settle(operation_id, &owner, WorkspaceOperationOutcome::Applied {
            result: json!({"outcome": "fast_forward"}),
            evidence: json!({"sourceCommit": verified.child_tip, "destinationBranch": row.base_branch}),
        }).await.map_err(WorktreeChangesError::merge_operation)?;
        Ok(())
    }
}

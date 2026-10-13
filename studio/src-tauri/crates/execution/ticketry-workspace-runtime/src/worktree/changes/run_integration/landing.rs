use super::super::{
    merge_executor::MergeExecutor,
    merge_identity::{self, MergeIntent},
    merge_preview,
};
use super::{RunWorktreeIntegrationService, VerifiedRunWorktree, WorktreeChangesError};
use crate::{
    workspace::operations::{WorkspaceOperationJournal, WorkspaceOperationOutcome},
    worktree::{create, status},
};
use std::path::Path;
use ticketry_entities::worktree;

impl RunWorktreeIntegrationService {
    pub(super) async fn land_locked(
        &self,
        operation_id: &str,
        row: &worktree::Model,
        repo: &Path,
        verified: &VerifiedRunWorktree,
    ) -> Result<(), WorktreeChangesError> {
        self.clean_base(row, repo).await?;
        let registered = status::registry::checkouts(self.status.git(), repo).await?;
        if let Some(destination) = registered
            .iter()
            .find(|item| item.branch.as_deref() == Some(&row.base_branch))
        {
            let checkout = Path::new(&destination.path)
                .canonicalize()
                .map_err(|_| WorktreeChangesError::checkout_missing())?;
            self.clean_base_checkout(&checkout).await?;
            let intent = MergeIntent {
                worktree_id: row.id.clone(),
                task_id: row.task_id.clone(),
                repository_digest: create::identity::repository_digest(repo),
                source_branch: row.branch.clone(),
                source_commit: verified.child_tip.clone(),
                destination_branch: row.base_branch.clone(),
                destination_commit: verified.base_tip.clone(),
                destination_checkout_identity: merge_preview::checkout_identity(&checkout),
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
            let lease_owner = format!("run-integration-{}", uuid::Uuid::new_v4().simple());
            let claim = journal
                .claim(operation_id, &lease_owner, 120)
                .await
                .map_err(WorktreeChangesError::merge_operation)?;
            match MergeExecutor::new(self.status.clone(), journal)
                .perform_locked(&claim, &intent)
                .await
            {
                WorkspaceOperationOutcome::Applied { .. } => Ok(()),
                WorkspaceOperationOutcome::Failed { code, message, .. } => {
                    Err(WorktreeChangesError::merge_blocked(
                        if code == "worktree_merge_preview_stale" {
                            "run_worktree_base_advanced"
                        } else {
                            "run_worktree_integration_failed"
                        },
                        message,
                    ))
                }
                WorkspaceOperationOutcome::Conflicted { .. } => {
                    Err(WorktreeChangesError::merge_blocked(
                        "run_worktree_integration_failed",
                        "Fast-forward integration unexpectedly conflicted.",
                    ))
                }
            }
        } else {
            self.land_ref_locked(operation_id, row, repo, verified)
                .await
        }
    }
}

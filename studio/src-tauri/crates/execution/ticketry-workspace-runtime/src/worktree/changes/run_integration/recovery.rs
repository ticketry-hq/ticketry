use super::super::{
    merge_executor::MergeExecutor, merge_identity::MergeIntent, merge_probe::MergeProbe,
};
use super::{
    RunWorktreeIntegrationResult, RunWorktreeIntegrationService, VerifiedRunWorktree,
    WorktreeChangesError,
};
use crate::workspace::operations::{
    ExternalObservation, OperationSubject, WorkspaceOperationJournal, WorkspaceOperationOutcome,
    WorkspaceStateProbe,
};
use sea_orm::{ActiveModelTrait, Set};
use serde_json::json;
use ticketry_entities::worktree;

impl RunWorktreeIntegrationService {
    /// Startup recovery observes the old effect without delivering an agent or repeating Git.
    pub async fn recover(
        &self,
        operation_id: &str,
        worktree_id: &str,
        base_tip: &str,
    ) -> Result<Option<RunWorktreeIntegrationResult>, WorktreeChangesError> {
        let row = self.row(worktree_id).await?;
        let journal = WorkspaceOperationJournal::new(self.status.work_items().clone());
        let Some(operation) = journal
            .find(operation_id)
            .await
            .map_err(WorktreeChangesError::merge_operation)?
        else {
            if row.status == "integrated" {
                return Err(WorktreeChangesError::merge_blocked(
                    "run_worktree_recovery_uncertain",
                    "The integrated checkout has no immutable integration intent; retain it for inspection.",
                ));
            }
            return Ok(None);
        };
        let intent = operation
            .intent_payload()
            .as_ref()
            .and_then(MergeIntent::decode)
            .ok_or_else(|| {
                WorktreeChangesError::merge_blocked(
                    "run_worktree_recovery_uncertain",
                    "The integration intent could not be decoded.",
                )
            })?;
        let repository = super::repository::recorded_repository(&row.repo_root)?;
        if intent.worktree_id != worktree_id
            || intent.destination_commit != base_tip
            || intent.task_id != row.task_id
            || intent.source_branch != row.branch
            || intent.destination_branch != row.base_branch
            || intent.repository_digest
                != crate::worktree::create::identity::repository_digest(&repository)
        {
            return Err(WorktreeChangesError::merge_blocked(
                "run_worktree_recovery_uncertain",
                "The integration intent does not match the retained Merge step.",
            ));
        }
        if operation.state != "applied" {
            if operation.state == "failed" {
                return Ok(None);
            }
            let subject = OperationSubject::of(&operation).ok_or_else(|| {
                WorktreeChangesError::merge_blocked(
                    "run_worktree_recovery_uncertain",
                    "The abandoned integration cannot be observed.",
                )
            })?;
            let probe = MergeProbe::new(MergeExecutor::new(self.status.clone(), journal.clone()));
            let mut observation = probe.observe(subject).await;
            if matches!(
                observation,
                ExternalObservation::Uncertain { .. } | ExternalObservation::Conflicting { .. }
            ) && intent.action == "fast_forward"
                && intent.source_commit != intent.destination_commit
            {
                // Owner edits or a rebase can make checkout inspection uncertain.
                // Observe the immutable integration commits through the base ref
                // without modifying the owner's checkout or operation.
                let repo = super::repository::recorded_repository(&row.repo_root)?;
                let _guard = self.status.repository_locks().acquire(&repo).await;
                let current = self
                    .tip(&repo, &format!("refs/heads/{}", intent.destination_branch))
                    .await?;
                if current == intent.destination_commit {
                    observation = ExternalObservation::Absent;
                } else if self
                    .status
                    .git()
                    .run(
                        &[
                            "merge-base",
                            "--is-ancestor",
                            &intent.source_commit,
                            &current,
                        ],
                        &repo,
                    )
                    .await?
                    .succeeded
                {
                    observation = ExternalObservation::Applied {
                        evidence: json!({"sourceCommit": intent.source_commit, "destinationBranch": intent.destination_branch}),
                    };
                }
            }
            match observation {
                ExternalObservation::Applied { evidence } => {
                    self.settle_recovered(
                        &journal,
                        &operation,
                        WorkspaceOperationOutcome::Applied {
                            result: json!({"adopted": true}),
                            evidence,
                        },
                    )
                    .await?;
                }
                ExternalObservation::Absent => {
                    self.settle_recovered(&journal, &operation, WorkspaceOperationOutcome::Failed {
                        code: "run_worktree_integration_interrupted".into(),
                        message: "The abandoned integration was not applied; re-enter the merge queue.".into(),
                        retryable: false,
                        cleanup_confirmed: true,
                    }).await?;
                    return Ok(None);
                }
                ExternalObservation::Uncertain { detail }
                | ExternalObservation::Conflicting { detail, .. } => {
                    return Err(WorktreeChangesError::merge_blocked(
                        "run_worktree_recovery_uncertain",
                        detail,
                    ))
                }
            }
        }
        let result = Self::result(&VerifiedRunWorktree {
            worktree_id: worktree_id.into(),
            base_tip: intent.destination_commit,
            child_tip: intent.source_commit,
        });
        let mut active: worktree::ActiveModel = row.into();
        active.status = Set("integrated".into());
        active.updated_at = Set(chrono::Utc::now().to_rfc3339());
        active.update(self.status.work_items()).await?;
        Ok(Some(result))
    }
    async fn settle_recovered(
        &self,
        journal: &WorkspaceOperationJournal,
        operation: &crate::workspace::operations::WorkspaceOperationRecord,
        outcome: WorkspaceOperationOutcome,
    ) -> Result<(), WorktreeChangesError> {
        // Startup has exclusive composition ownership. A Git effect may have
        // completed immediately before its previous process disappeared.
        let live_owner = operation.lease_owner.as_deref().filter(|_| {
            operation
                .lease_expires_at
                .as_deref()
                .is_some_and(|expires| {
                    chrono::NaiveDateTime::parse_from_str(expires, "%Y-%m-%d %H:%M:%S%.f")
                        .is_ok_and(|time| time.and_utc() > chrono::Utc::now())
                })
        });
        let owner = if let Some(owner) = live_owner {
            owner.to_owned()
        } else {
            let owner = format!("run-recovery-{}", uuid::Uuid::new_v4().simple());
            journal
                .claim(&operation.operation_id, &owner, 120)
                .await
                .map_err(WorktreeChangesError::merge_operation)?;
            owner
        };
        journal
            .settle(&operation.operation_id, &owner, outcome)
            .await
            .map_err(WorktreeChangesError::merge_operation)?;
        Ok(())
    }
}

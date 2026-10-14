//! Automatic removal of integrated ephemeral checkout records.
use super::{
    error::WorktreeDiscardError, identity, plan::DiscardPlan, service::WorktreeDiscardService,
};
use crate::worktree::integrated;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::worktree;

impl WorktreeDiscardService {
    /// Sweep completed run worktrees, retaining manual and unproven records.
    pub async fn sweep_integrated(&self) -> Result<usize, WorktreeDiscardError> {
        self.reconciler().reconcile().await?;
        if !crate::worktree::edition_policy::run_worktrees_enabled() {
            return Ok(0);
        }
        let rows = worktree::Entity::find()
            .filter(worktree::Column::Status.eq("integrated"))
            .filter(worktree::Column::Ephemeral.eq(true))
            .all(self.executor.work_items())
            .await?;
        let mut removed = 0;
        for row in rows {
            let Some(tip) = integrated::tip(self.executor.work_items(), &row.id).await? else {
                continue;
            };
            let plan = DiscardPlan::for_row(&row);
            if !self
                .executor
                .prepare_integrated_cleanup(&plan, &tip)
                .await?
            {
                continue;
            }
            let operation_id = uuid::Uuid::new_v4().to_string();
            let mut intent = identity::intent(&operation_id, &plan);
            intent.intent_version = 2;
            intent.payload["integratedTip"] = serde_json::json!(tip);
            self.executor.journal().prepare(intent).await?;
            let claim = self
                .executor
                .journal()
                .claim(
                    &operation_id,
                    &format!("run-cleanup-{}", uuid::Uuid::new_v4()),
                    120,
                )
                .await?;
            match self.executor.perform(&claim).await {
                crate::workspace::operations::WorkspaceOperationOutcome::Applied { .. } => {
                    removed += 1
                }
                crate::workspace::operations::WorkspaceOperationOutcome::Failed {
                    code, ..
                } if code == "run_worktree_cleanup_deferred" => {}
                crate::workspace::operations::WorkspaceOperationOutcome::Failed {
                    code,
                    message,
                    ..
                } => return Err(super::service::failure(&code, &message)),
                crate::workspace::operations::WorkspaceOperationOutcome::Conflicted {
                    code,
                    message,
                    ..
                } => return Err(WorktreeDiscardError::external_conflict(&code, &message)),
            }
        }
        Ok(removed)
    }
}

impl super::executor::DiscardExecutor {
    pub(super) async fn prepare_integrated_cleanup(
        &self,
        plan: &DiscardPlan,
        expected: &str,
    ) -> Result<bool, WorktreeDiscardError> {
        let _guard = self.locks.acquire(&plan.repository).await;
        self.integrated_eligible(plan, expected).await
    }
    pub(super) async fn integrated_eligible(
        &self,
        plan: &DiscardPlan,
        expected: &str,
    ) -> Result<bool, WorktreeDiscardError> {
        let Some(row) = worktree::Entity::find_by_id(&plan.worktree_id)
            .one(self.work_items())
            .await?
        else {
            return Ok(false);
        };
        if row.status != "integrated"
            || !row.ephemeral
            || integrated::tip(self.work_items(), &row.id)
                .await?
                .as_deref()
                != Some(expected)
        {
            return Ok(false);
        }
        let landed = self
            .git()
            .run(
                &[
                    "merge-base",
                    "--is-ancestor",
                    expected,
                    &format!("refs/heads/{}", row.base_branch),
                ],
                &plan.repository,
            )
            .await?;
        if !landed.succeeded {
            return Ok(false);
        }
        if super::integrated_occupancy::occupied(self.work_items(), plan).await? {
            return Ok(false);
        }
        let observation =
            super::git_effects::observe(self.git(), &plan.repository, &plan.checkout, &plan.branch)
                .await?;
        if observation.conflict().is_some() {
            return Ok(false);
        }
        if observation.checkout == super::git_effects::CheckoutState::Present {
            let status = self
                .git()
                .run(
                    &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
                    &plan.checkout,
                )
                .await?;
            if !status.succeeded {
                return Err(WorktreeDiscardError::git_failed(
                    "Could not verify the integrated checkout is clean.",
                    status.trimmed_stderr(),
                ));
            }
            if status.stdout_truncated || !status.stdout.is_empty() {
                return Ok(false);
            }
        }
        if observation.branch == super::git_effects::BranchState::Present {
            let reference = format!("refs/heads/{}^{{commit}}", plan.branch);
            let tip = self
                .git()
                .run(&["rev-parse", "--verify", &reference], &plan.repository)
                .await?;
            if !tip.succeeded {
                return Err(WorktreeDiscardError::git_failed(
                    "Could not verify the integrated branch tip.",
                    tip.trimmed_stderr(),
                ));
            }
            if tip.stdout_truncated || !tip.stdout_valid_utf8 || tip.trimmed_stdout() != expected {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

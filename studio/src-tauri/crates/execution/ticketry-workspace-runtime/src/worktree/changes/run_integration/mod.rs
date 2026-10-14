//! Internal execution seam for landing a parallel run; never a GraphQL mutation.
mod adoption;
mod base;
mod landing;
mod recovery;
mod ref_landing;
mod verification;
use super::{repository, WorktreeChangesError};
use crate::worktree::status::{RepositoryLocks, WorktreeStatusService};
use sea_orm::{ActiveModelTrait, EntityTrait, QueryFilter, Set};
use ticketry_entities::worktree;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedRunWorktree {
    pub worktree_id: String,
    pub base_tip: String,
    pub child_tip: String,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunWorktreeIntegrationResult {
    pub base_tip: String,
    pub child_tip: String,
    pub integrated_range: String,
}
#[derive(Clone)]
pub struct RunWorktreeIntegrationService {
    status: WorktreeStatusService,
}
impl RunWorktreeIntegrationService {
    pub fn new(status: WorktreeStatusService) -> Self {
        Self {
            status: WorktreeStatusService::with_locks(
                status.work_items().clone(),
                RepositoryLocks::shared(),
            ),
        }
    }
    async fn row(&self, id: &str) -> Result<worktree::Model, WorktreeChangesError> {
        if !crate::worktree::edition_policy::run_worktrees_enabled() {
            return Err(WorktreeChangesError::merge_blocked(
                "run_worktree_edition_unavailable",
                "This run worktree is preserved for the Core edition.",
            ));
        }
        let row = worktree::Entity::find_by_id(id)
            .filter(crate::worktree::edition_policy::visible_rows())
            .one(self.status.work_items())
            .await?
            .ok_or_else(WorktreeChangesError::not_found)?;
        if !row.ephemeral {
            return Err(WorktreeChangesError::merge_blocked(
                "run_worktree_required",
                "Only run worktrees can be integrated by a Merge step.",
            ));
        }
        Ok(row)
    }
    pub async fn base_tip(&self, id: &str) -> Result<String, WorktreeChangesError> {
        let row = self.row(id).await?;
        let repo = repository::recorded_repository(&row.repo_root)?;
        let _guard = self.status.repository_locks().acquire(&repo).await;
        self.clean_base(&row, &repo).await?;
        self.tip(&repo, &format!("refs/heads/{}", row.base_branch))
            .await
    }
    async fn tip(
        &self,
        repo: &std::path::Path,
        name: &str,
    ) -> Result<String, WorktreeChangesError> {
        let output = self
            .status
            .git()
            .run(&["rev-parse", "--verify", name], repo)
            .await?;
        if !output.succeeded || output.stdout_truncated || !output.stdout_valid_utf8 {
            return Err(WorktreeChangesError::merge_blocked(
                "run_worktree_git_failed",
                format!("{}{}", output.stdout, output.stderr),
            ));
        }
        Ok(output.trimmed_stdout().to_owned())
    }
    pub async fn verify(
        &self,
        id: &str,
        base_tip: &str,
    ) -> Result<VerifiedRunWorktree, WorktreeChangesError> {
        let row = self.row(id).await?;
        let repo = repository::recorded_repository(&row.repo_root)?;
        let _guard = self.status.repository_locks().acquire(&repo).await;
        self.clean_base(&row, &repo).await?;
        let child_tip = self.verify_locked(&row, base_tip, true).await?;
        Ok(VerifiedRunWorktree {
            worktree_id: id.into(),
            base_tip: base_tip.into(),
            child_tip,
        })
    }
    pub async fn integrate(
        &self,
        operation_id: &str,
        verified: &VerifiedRunWorktree,
    ) -> Result<RunWorktreeIntegrationResult, WorktreeChangesError> {
        let row = self.row(&verified.worktree_id).await?;
        let repo = repository::recorded_repository(&row.repo_root)?;
        let _guard = self.status.repository_locks().acquire(&repo).await;
        if row.status == "integrated" {
            self.assert_recorded_integration(operation_id, &row, &repo, verified)
                .await?;
            return Ok(Self::result(verified));
        }
        let current_base = self
            .tip(&repo, &format!("refs/heads/{}", row.base_branch))
            .await?;
        let already_landed = current_base == verified.child_tip;
        let head = self
            .verify_locked(&row, &verified.base_tip, !already_landed)
            .await?;
        if head != verified.child_tip {
            return Err(WorktreeChangesError::merge_blocked(
                "run_worktree_head_changed",
                "The child tip changed after verification.",
            ));
        }
        if already_landed {
            self.record_already_landed(operation_id, &row, &repo, verified)
                .await?;
        } else {
            self.land_locked(operation_id, &row, &repo, verified)
                .await?;
        }
        let mut active: worktree::ActiveModel = row.into();
        active.status = Set("integrated".into());
        active.updated_at = Set(chrono::Utc::now().to_rfc3339());
        active.update(self.status.work_items()).await?;
        Ok(Self::result(verified))
    }
    fn result(verified: &VerifiedRunWorktree) -> RunWorktreeIntegrationResult {
        RunWorktreeIntegrationResult {
            base_tip: verified.base_tip.clone(),
            child_tip: verified.child_tip.clone(),
            integrated_range: format!("{}..{}", verified.base_tip, verified.child_tip),
        }
    }
}

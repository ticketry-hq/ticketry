use super::{RunWorktreeIntegrationService, WorktreeChangesError};
use crate::worktree::status::{self, GitOutcome};
use std::path::Path;
use ticketry_entities::worktree;

pub(super) fn failure(
    code: &'static str,
    reason: &str,
    output: &GitOutcome,
) -> WorktreeChangesError {
    WorktreeChangesError::merge_blocked(
        code,
        format!("{reason}\n{}{}", output.stdout, output.stderr),
    )
}
impl RunWorktreeIntegrationService {
    pub(super) async fn verify_locked(
        &self,
        row: &worktree::Model,
        base_tip: &str,
        check_base: bool,
    ) -> Result<String, WorktreeChangesError> {
        let (repo, checkout) = super::repository::recorded_paths(&row.repo_root, &row.path)?;
        super::repository::validate_membership(self.status.git(), &repo, &checkout).await?;
        let branch = self
            .status
            .git()
            .run(&["symbolic-ref", "--quiet", "--short", "HEAD"], &checkout)
            .await?;
        if !branch.succeeded || branch.trimmed_stdout() != row.branch {
            return Err(failure(
                "run_worktree_wrong_branch",
                "The recorded branch is not checked out.",
                &branch,
            ));
        }
        self.clean_checkout(&checkout).await?;
        let head = self.tip(&checkout, "HEAD").await?;
        let ancestor = self
            .status
            .git()
            .run(&["merge-base", "--is-ancestor", base_tip, &head], &repo)
            .await?;
        if !ancestor.succeeded {
            return Err(failure(
                "run_worktree_not_rebased",
                "The base tip is not an ancestor of HEAD.",
                &ancestor,
            ));
        }
        let registry = status::registry::checkouts(self.status.git(), &repo).await?;
        if !registry.iter().any(|item| {
            item.branch.as_deref() == Some(&row.branch)
                && status::registry::same_path(&item.path, &checkout)
        }) {
            return Err(WorktreeChangesError::merge_blocked(
                "run_worktree_wrong_branch",
                "The recorded checkout no longer owns its branch.",
            ));
        }
        if check_base {
            let current = self
                .tip(&repo, &format!("refs/heads/{}", row.base_branch))
                .await?;
            if current != base_tip {
                return Err(WorktreeChangesError::merge_blocked("run_worktree_base_advanced", format!("the base advanced during your turn\nexpected: {base_tip}\nactual: {current}")));
            }
        }
        Ok(head)
    }
    pub(super) async fn clean_checkout(&self, checkout: &Path) -> Result<(), WorktreeChangesError> {
        let git = self.status.git();
        // REBASE_HEAD can survive a completed rebase; its state directories
        // establish an active rebase, while the pseudo-ref is only diagnostic.
        for name in [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
        ] {
            let output = git
                .run(&["rev-parse", "--git-path", name], checkout)
                .await?;
            if !output.succeeded || output.stdout_truncated || !output.stdout_valid_utf8 {
                return Err(failure(
                    "run_worktree_git_failed",
                    "Could not inspect Git operation state.",
                    &output,
                ));
            }
            let path = std::path::PathBuf::from(output.trimmed_stdout());
            let path = if path.is_absolute() {
                path
            } else {
                checkout.join(path)
            };
            if path.exists() {
                return Err(failure(
                    "run_worktree_operation_in_progress",
                    "A Git operation is in progress.",
                    &output,
                ));
            }
        }
        let output = git
            .run(
                &["status", "--porcelain=v1", "--untracked-files=all"],
                checkout,
            )
            .await?;
        if !output.succeeded || output.stdout_truncated || !output.stdout_valid_utf8 {
            return Err(failure(
                "run_worktree_git_failed",
                "Could not inspect checkout status.",
                &output,
            ));
        }
        if !output.stdout.is_empty() {
            return Err(failure(
                "run_worktree_dirty",
                "The checkout must be clean.",
                &output,
            ));
        }
        Ok(())
    }
}

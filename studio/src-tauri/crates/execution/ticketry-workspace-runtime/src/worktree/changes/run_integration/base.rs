use super::{RunWorktreeIntegrationService, WorktreeChangesError};
use crate::worktree::status;
use std::path::Path;
use ticketry_entities::worktree;

impl RunWorktreeIntegrationService {
    pub(super) async fn clean_base(
        &self,
        row: &worktree::Model,
        repo: &Path,
    ) -> Result<(), WorktreeChangesError> {
        let registered = status::registry::checkouts(self.status.git(), repo).await?;
        if let Some(destination) = registered
            .iter()
            .find(|item| item.branch.as_deref() == Some(&row.base_branch))
        {
            let checkout = Path::new(&destination.path)
                .canonicalize()
                .map_err(|_| WorktreeChangesError::checkout_missing())?;
            self.clean_base_checkout(&checkout).await?;
        }
        // Git detaches HEAD during a rebase. Its head-name retains which
        // branch owns that operation even though worktree porcelain does not.
        for checkout in registered.iter().filter(|item| item.branch.is_none()) {
            for name in ["rebase-merge/head-name", "rebase-apply/head-name"] {
                let path = self
                    .status
                    .git()
                    .run(
                        &["rev-parse", "--git-path", name],
                        Path::new(&checkout.path),
                    )
                    .await?;
                if !path.succeeded || path.stdout_truncated || !path.stdout_valid_utf8 {
                    return Err(super::verification::failure(
                        "run_worktree_git_failed",
                        "Could not inspect the base rebase identity.",
                        &path,
                    ));
                }
                let path = std::path::PathBuf::from(path.trimmed_stdout());
                let path = if path.is_absolute() {
                    path
                } else {
                    Path::new(&checkout.path).join(path)
                };
                if std::fs::read_to_string(path)
                    .is_ok_and(|head| head.trim() == format!("refs/heads/{}", row.base_branch))
                {
                    return Err(WorktreeChangesError::merge_blocked("run_worktree_base_operation_in_progress", "A rebase of the base branch is in progress. Finish or abort it before merging."));
                }
            }
        }
        Ok(())
    }

    pub(super) async fn clean_base_checkout(
        &self,
        checkout: &Path,
    ) -> Result<(), WorktreeChangesError> {
        self.clean_checkout(checkout).await.map_err(|error| {
            let code = match error.code_str() {
                "run_worktree_dirty" => "run_worktree_base_dirty",
                "run_worktree_operation_in_progress" => "run_worktree_base_operation_in_progress",
                _ => return error,
            };
            WorktreeChangesError::merge_blocked(
                code,
                format!("The base checkout is blocked: {error}"),
            )
        })
    }
}

//! Parallel Merge needs an explicitly recorded branch destination.
use super::error::{WorktreeCreateError, WorktreeCreateErrorCode};

pub(super) fn validate(
    ephemeral: bool,
    base_ref: &str,
    base_commit: &str,
) -> Result<(), WorktreeCreateError> {
    // Creation records detached HEAD as the commit in both fields. Never
    // infer a destination branch from branches containing that commit.
    if ephemeral && base_ref == base_commit {
        return Err(WorktreeCreateError::new(
            WorktreeCreateErrorCode::OperationInvalid,
            "Parallel run worktrees cannot start from detached HEAD. Switch the shared checkout to a named branch, then start a new run. A previously recorded creation cannot change its base. No checkout has been created by this attempt.",
        ));
    }
    Ok(())
}

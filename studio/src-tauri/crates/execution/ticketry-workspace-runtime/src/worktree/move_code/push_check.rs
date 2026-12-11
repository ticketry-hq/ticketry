//! Read-only check that the source Mac can push the ticket branch, so Move
//! here and Send to can be shown unavailable before a Move starts.

use std::time::Duration;

use crate::{worktree::status::RunOptions, WorktreeOperations};

use super::{git, local, MoveCodeError};
use MoveCodeError as Failure;

/// Short enough to answer a target list inside one Board command reply.
const PUSH_CHECK: RunOptions = RunOptions {
    max_output_bytes: 16 * 1024,
    timeout: Duration::from_secs(10),
};

impl WorktreeOperations {
    /// Ask the push remote, without sending anything, whether this Mac may
    /// update the ticket branch. A forced dry run tests access and
    /// credentials only, so the remote branch's position cannot refuse it.
    pub async fn check_move_push(&self, task_id: &str) -> Result<(), MoveCodeError> {
        let local = local::resolve(self, task_id).await?;
        let repository = local.repository.ok_or(Failure::MissingRemote)?;
        let checkout = local.checkout.ok_or(Failure::CheckoutUnavailable)?;
        let git = self.status_service().git();
        let remote = git::remote(git, &repository, true).await?;
        let head = git::head(git, &checkout.path).await?;
        let refspec = format!("+{head}:refs/heads/{}", checkout.branch);
        git::transfer_with(
            git,
            &checkout.path,
            &[
                // Never wait on a person for a password during a readiness check.
                "-c",
                "credential.interactive=false",
                "push",
                "--dry-run",
                // A local pre-push hook is not access; it must not slow or refuse this check.
                "--no-verify",
                "--porcelain",
                "--",
                &remote.name,
                &refspec,
            ],
            Failure::PushFailed,
            PUSH_CHECK,
        )
        .await
    }
}

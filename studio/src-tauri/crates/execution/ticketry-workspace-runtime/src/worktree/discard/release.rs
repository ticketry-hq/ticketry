//! Git release effects shared by confirmed discard and safe automatic cleanup.
use super::{
    error::WorktreeDiscardError,
    executor::{conflicted, retryable, DiscardExecutor},
    git_effects::{self, BranchState, CheckoutState, DiscardObservation},
    plan::DiscardPlan,
    settlement::Removal,
};
use crate::workspace::operations::WorkspaceOperationOutcome;
use serde_json::json;

impl DiscardExecutor {
    /// Complete whichever of the three removal steps Git still owes, and prove
    /// the result before anything is written.
    pub(super) async fn release(
        &self,
        plan: &DiscardPlan,
        integrated_tip: Option<&str>,
    ) -> Result<Removal, WorkspaceOperationOutcome> {
        let observation = self.observe(plan).await?;
        if let Some((code, detail)) = observation.conflict() {
            return Err(conflicted(
                code,
                detail,
                json!({
                    "conflict": code,
                    "branch": plan.branch,
                    "checkoutName": plan.checkout_name,
                }),
            ));
        }

        let mut removal = Removal::default();
        match observation.checkout {
            CheckoutState::Present => {
                if integrated_tip.is_some() {
                    self.step(git_effects::remove_integrated(
                        self.git(),
                        &plan.repository,
                        &plan.checkout,
                    ))
                    .await?;
                } else {
                    self.step(git_effects::remove(
                        self.git(),
                        &plan.repository,
                        &plan.checkout,
                    ))
                    .await?;
                }
                removal.checkout_removed = true;
            }
            CheckoutState::Stale => {
                self.step(git_effects::prune(self.git(), &plan.repository))
                    .await?;
                removal.pruned = true;
            }
            CheckoutState::Absent => {}
            CheckoutState::Foreign { .. } => unreachable!("a conflict already returned above"),
        }
        if observation.branch == BranchState::Present {
            if let Some(tip) = integrated_tip {
                let current = self.observe(plan).await?;
                if let Some((code, detail)) = current.conflict() {
                    return Err(conflicted(code, detail, json!({ "conflict": code })));
                }
                if current.branch == BranchState::Present {
                    self.step(git_effects::delete_integrated_branch(
                        self.git(),
                        &plan.repository,
                        &plan.branch,
                        tip,
                    ))
                    .await?;
                    removal.branch_deleted = true;
                }
            } else {
                self.step(git_effects::delete_branch(
                    self.git(),
                    &plan.repository,
                    &plan.branch,
                ))
                .await?;
                removal.branch_deleted = true;
            }
        }

        // Git, not this function's own bookkeeping, decides whether the
        // checkout and the ref are actually released.
        let proved = self.observe(plan).await?;
        if !proved.settled() {
            return Err(WorkspaceOperationOutcome::Failed {
                code: "worktree_git_failed".to_owned(),
                message: "Git still holds the task checkout or its branch after the discard."
                    .to_owned(),
                // Whatever survives is still exactly this operation's own
                // subject, so the next attempt completes the missing step.
                retryable: true,
                cleanup_confirmed: true,
            });
        }
        Ok(removal)
    }

    pub(super) async fn observe(
        &self,
        plan: &DiscardPlan,
    ) -> Result<DiscardObservation, WorkspaceOperationOutcome> {
        git_effects::observe(self.git(), &plan.repository, &plan.checkout, &plan.branch)
            .await
            .map_err(|error| retryable(error.code_str(), error.to_string()))
    }

    /// One Git step. A refusal is retryable: nothing was force-cleaned, and the
    /// next pass re-observes before it acts again.
    async fn step(
        &self,
        effect: impl std::future::Future<Output = Result<(), WorktreeDiscardError>>,
    ) -> Result<(), WorkspaceOperationOutcome> {
        effect
            .await
            .map_err(|error| retryable(error.code_str(), error.to_string()))
    }
}

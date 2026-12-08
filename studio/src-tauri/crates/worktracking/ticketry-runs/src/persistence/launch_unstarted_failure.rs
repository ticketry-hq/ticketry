//! Failing a Launch Effect nobody started, in one write.
//!
//! A replacement that could not end the work item's previous agent settles
//! its destination failed so recovery never starts it. Claiming the effect
//! and recording the outcome as two writes would leave it leased with no
//! outcome if the second failed, and an expired lease is claimable again, so
//! both happen in the one transaction that records the outcome.

use super::launch_outcome::{LaunchOutcome, LeaseRule, RecordedLaunch};
use super::{EffectService, RunsPersistenceError};

impl EffectService {
    /// Settles a prepared effect, one whose lease expired, or one `owner`
    /// already holds as failed with cleanup confirmed (nothing ran). An
    /// effect already failed with `code` answers as settled; another
    /// executor's live lease, or a different outcome, is a `LaunchConflict`.
    pub async fn fail_unstarted(
        &self,
        effect_id: &str,
        owner: &str,
        code: &str,
        message: &str,
        retryable: bool,
    ) -> Result<RecordedLaunch, RunsPersistenceError> {
        self.settle(
            effect_id,
            owner,
            LaunchOutcome::Failed {
                code: code.to_owned(),
                message: message.to_owned(),
                retryable,
                cleanup_confirmed: true,
            },
            &super::launch_outcome::NoLaunchSettlementParticipant,
            LeaseRule::Unstarted,
        )
        .await
    }
}

//! Preparing and leasing a chat launch through the Terminal Launch boundary.
//!
//! A chat launch is resolved through launch authority exactly like an
//! interactive terminal launch, then prepared through
//! [`TerminalLaunchService::prepare_with_participant`]: the launch material
//! and the chat host's participant commit in one IMMEDIATE transaction. The
//! lease is claimed the same way a terminal launch claims it before its
//! runtime is touched. Nothing here speaks to a chat host.

use ticketry_launch::{CreateTerminalSession, TerminalLaunchError};
use ticketry_runs::{LaunchPreparationParticipant, RunsPersistenceError};

use super::execution::LEASE_SECONDS;
use super::TerminalLaunchService;

/// A prepared chat launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChatPreparation {
    pub(crate) agent_run_id: String,
    pub(crate) effect_id: String,
    /// The same client request was prepared before: nothing was written and
    /// nothing may be claimed or sent.
    pub(crate) reused: bool,
}

impl TerminalLaunchService {
    /// Resolves `request` through authority (which admits a chat's provider
    /// and model) and prepares it with the chat `participant`.
    pub(crate) async fn prepare_chat(
        &self,
        request: CreateTerminalSession,
        participant: &dyn LaunchPreparationParticipant,
    ) -> Result<ChatPreparation, TerminalLaunchError> {
        let request = self.resolve_material(request).await?;
        let accepted = self.prepare_with_participant(request, participant).await?;
        Ok(ChatPreparation {
            effect_id: accepted.effect_id().to_owned(),
            reused: accepted.reused(),
            agent_run_id: accepted.agent_run_id,
        })
    }

    /// Leases a prepared chat launch to this service, returning the owner.
    pub(crate) async fn claim_chat(&self, effect_id: &str) -> Result<String, RunsPersistenceError> {
        self.runs
            .effects()
            .claim(effect_id, &self.lease_owner, LEASE_SECONDS)
            .await?;
        Ok(self.lease_owner.clone())
    }
}

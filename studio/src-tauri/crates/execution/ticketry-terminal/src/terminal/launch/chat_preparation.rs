//! Preparing and leasing a chat launch through the Terminal Launch boundary.
//!
//! A chat launch is resolved through launch authority exactly like an
//! interactive terminal launch, then prepared through
//! [`TerminalLaunchService::prepare_with_participant`]: the launch material
//! and the chat host's participant commit in one IMMEDIATE transaction. The
//! lease is claimed the same way a terminal launch claims it before its
//! runtime is touched. Nothing here speaks to a chat host.
//!
//! A repeated request keeps the material it was first given. Settings may have
//! changed since, and resolving it again would refuse a caller who only lost
//! the answer.

use sea_orm::EntityTrait;
use ticketry_entities::{launch_effect, launch_material};
use ticketry_launch::{CreateTerminalSession, TerminalLaunchError};
use ticketry_runs::{LaunchPreparationParticipant, RunsPersistenceError};

use super::execution::LEASE_SECONDS;
use super::service::{compact, storage};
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
    /// and model) and prepares it with the chat `participant`. The same words
    /// under a request id seen before are prepared as they were then.
    pub(crate) async fn prepare_chat(
        &self,
        request: CreateTerminalSession,
        participant: &dyn LaunchPreparationParticipant,
    ) -> Result<ChatPreparation, TerminalLaunchError> {
        let request = match self.first_material(&request).await? {
            Some(first) => first,
            None => self.resolve_material(request).await?,
        };
        let accepted = self.prepare_with_participant(request, participant).await?;
        Ok(ChatPreparation {
            effect_id: accepted.effect_id().to_owned(),
            reused: accepted.reused(),
            agent_run_id: accepted.agent_run_id,
        })
    }

    /// `request` with the material its id was first launched with, or `None`
    /// when the id is new or now asks for something else.
    async fn first_material(
        &self,
        request: &CreateTerminalSession,
    ) -> Result<Option<CreateTerminalSession>, TerminalLaunchError> {
        let Some((material, Some(effect))) =
            launch_material::Entity::find_by_id(request.effect_id())
                .find_also_related(launch_effect::Entity)
                .one(&self.database)
                .await
                .map_err(storage)?
        else {
            return Ok(None);
        };
        if !asks_the_same(request, &material) {
            return Ok(None);
        }
        Ok(Some(CreateTerminalSession {
            provider: material.provider,
            profile: material.profile,
            model: material.model,
            reasoning: material.reasoning,
            policy_reference: effect.policy_reference,
            prompt: material.prompt,
            required_skills: serde_json::from_value(material.required_skills).unwrap_or_default(),
            design_directory_identity: material.design_directory_identity,
            document_relative_path: material.doc_rel_path,
            ..request.clone()
        }))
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

/// Whether the caller's own words still ask for `first`. A provider or model
/// left out asks for whatever the settings chose then.
fn asks_the_same(request: &CreateTerminalSession, first: &launch_material::Model) -> bool {
    let kept = |asked: &Option<String>, first: &Option<String>| {
        let asked = asked.as_deref().map(str::trim).unwrap_or_default();
        asked.is_empty() || first.as_deref() == Some(asked)
    };
    // The recorded prompt may start with the instructions set for every
    // Instant launch, which are not the caller's.
    let words = request.prompt.as_deref().map(str::trim).unwrap_or_default();
    let same_words = first
        .prompt
        .as_deref()
        .and_then(|prompt| prompt.strip_suffix(words))
        .is_some_and(|before| before.is_empty() || before.ends_with("\n\n"));
    same_words
        && first.scope == request.kind.scope()
        && first.project_id == compact(&request.project_id)
        && first.module_id == compact(&request.module_id)
        && kept(&request.provider, &first.provider)
        && kept(&request.model, &first.model)
}

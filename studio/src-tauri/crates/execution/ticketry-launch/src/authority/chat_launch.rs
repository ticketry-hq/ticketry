//! What a chat launch (host `t3_thread`) may run with, decided before the
//! launch is prepared, so a refusal writes nothing.
//!
//! The chat host runs Claude and Codex only (`provider_instance` in
//! ticketry-chat-host). A chat may name a model; it is kept only when it is in
//! the resolved provider's model catalog and no profile governs the launch,
//! the same pairing Settings enforces for the global default.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::{agent_model, provider};

use super::error::LaunchAuthorityError;
use super::material::ResolvedLaunchMaterial;
use super::sources::submitted;

/// The providers the chat host can run.
const CHAT_PROVIDERS: [&str; 2] = ["claude", "codex"];

/// Refuses a provider the chat host cannot run, and resolves the caller's
/// model through the catalog.
pub(super) async fn admit_chat_material(
    database: &DatabaseConnection,
    requested_model: Option<&str>,
    material: &mut ResolvedLaunchMaterial,
) -> Result<(), LaunchAuthorityError> {
    let provider_slug = material.provider.clone().unwrap_or_default();
    if !CHAT_PROVIDERS.contains(&provider_slug.as_str()) {
        return Err(LaunchAuthorityError::unresolvable(format!(
            "The chat host cannot run '{provider_slug}'."
        )));
    }
    let Some(model) = submitted(requested_model) else {
        return Ok(());
    };
    if material.profile.is_some() {
        return Err(LaunchAuthorityError::unresolvable(
            "A Codex profile chooses its own model; a chat cannot name another.",
        ));
    }
    let provider_id = provider::Entity::find()
        .filter(provider::Column::Slug.eq(&provider_slug))
        .one(database)
        .await?
        .map(|row| row.id);
    let listed = match provider_id {
        Some(provider_id) => agent_model::Entity::find()
            .filter(agent_model::Column::ProviderId.eq(provider_id))
            .filter(agent_model::Column::Name.eq(model))
            .one(database)
            .await?
            .is_some(),
        None => false,
    };
    if !listed {
        return Err(LaunchAuthorityError::unresolvable(format!(
            "Model '{model}' is not in the catalog for provider '{provider_slug}'."
        )));
    }
    if material.model.as_deref() != Some(model) {
        // The resolved reasoning level belonged to the resolved model.
        material.reasoning = None;
    }
    material.model = Some(model.to_owned());
    Ok(())
}

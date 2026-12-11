use std::collections::HashMap;
use ticketry_entities::StringList;

use sea_orm::{DatabaseConnection, DbErr, EntityTrait, QueryOrder};

use super::uuid;
use crate::work_management::read_types as output;
use ticketry_entities::{agent_model, agent_model_reasoning_level, provider, reasoning_level};
use ticketry_provider::{provider_contract, Provider};

pub async fn providers(database: &DatabaseConnection) -> Result<Vec<output::Provider>, DbErr> {
    let activated = ticketry_settings::current_provider_activation(database).await?;
    Ok(provider::Entity::find()
        .order_by_asc(provider::Column::Slug)
        .all(database)
        .await?
        .into_iter()
        .map(|row| {
            let supports_unattended = Provider::from_slug(&row.slug)
                .map_or(row.supports_unattended, |provider| {
                    provider_contract(provider).metadata().supports_unattended
                });
            output::Provider {
                id: uuid(&row.id),
                activated: activated
                    .as_ref()
                    .map_or(row.activated, |active| active.contains(&row.slug)),
                slug: row.slug,
                supports_unattended,
            }
        })
        .collect())
}

pub async fn reasoning_levels(
    database: &DatabaseConnection,
) -> Result<Vec<output::ReasoningLevel>, DbErr> {
    Ok(reasoning_level::Entity::find()
        .order_by_asc(reasoning_level::Column::Name)
        .all(database)
        .await?
        .into_iter()
        .map(|row| output::ReasoningLevel {
            id: uuid(&row.id),
            name: row.name,
        })
        .collect())
}

pub async fn agent_models(database: &DatabaseConnection) -> Result<Vec<output::AgentModel>, DbErr> {
    let providers: HashMap<String, String> = provider::Entity::find()
        .all(database)
        .await?
        .into_iter()
        .map(|row| (row.id, row.slug))
        .collect();
    let relations = agent_model_reasoning_level::Entity::find()
        .all(database)
        .await?;
    let mut rows = agent_model::Entity::find().all(database).await?;
    rows.sort_by_key(|row| {
        (
            providers.get(&row.provider_id).cloned().unwrap_or_default(),
            row.name.clone(),
        )
    });
    Ok(rows
        .into_iter()
        .map(|row| output::AgentModel {
            id: uuid(&row.id),
            provider: uuid(&row.provider_id),
            name: row.name,
            permitted_reasoning_levels: StringList(
                relations
                    .iter()
                    .filter(|relation| relation.agent_model_id == row.id)
                    .map(|relation| uuid(&relation.reasoning_level_id))
                    .collect(),
            ),
        })
        .collect())
}

use std::collections::BTreeSet;

use sea_orm::{ConnectionTrait, DbErr, EntityTrait};
use ticketry_entities::provider;

use crate::entities::app_settings;

use super::{actor::local_board_actor, preferences::PROVIDER_ACTIVATION};

/// A person's activation list, with an empty list when their preference has
/// not been configured. The legacy provider flags serve unshared installs.
pub async fn current_provider_activation(
    database: &impl ConnectionTrait,
) -> Result<Option<BTreeSet<String>>, DbErr> {
    let Some(actor) = local_board_actor(database).await? else {
        return Ok(None);
    };
    provider_activation_for_person(database, &actor.person_id).await.map(Some)
}

pub async fn provider_activation_for_person(
    database: &impl ConnectionTrait,
    person_id: &str,
) -> Result<BTreeSet<String>, DbErr> {
    let row = app_settings::Entity::find_by_id((
        format!("person:{person_id}"),
        PROVIDER_ACTIVATION.to_owned(),
    ))
    .one(database)
    .await?;
    row.map(|row| {
        serde_json::from_str(&row.value)
            .map_err(|error| DbErr::Custom(format!("Invalid provider activation: {error}")))
    })
    .transpose()
    .map(|list| list.unwrap_or_default())
}

pub async fn current_provider_is_active(
    database: &impl ConnectionTrait,
    provider: &provider::Model,
) -> Result<bool, DbErr> {
    Ok(current_provider_activation(database)
        .await?
        .map_or(provider.activated, |active| active.contains(&provider.slug)))
}

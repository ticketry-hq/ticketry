//! Move the previous installation preferences into its first Person's scope.
//! Joining an existing Person takes that Person's choices from the board.

use sea_orm::{
    prelude::DateTimeUtc, ColumnTrait, DatabaseTransaction, DbErr, EntityTrait, QueryFilter,
};
use ticketry_entities::provider;

use crate::{
    app_settings::put_row, entities::app_settings,
    global_launch_default::read_legacy_global_launch_default,
};

use super::preferences;

pub(super) async fn seed(transaction: &DatabaseTransaction, person_id: &str) -> Result<(), DbErr> {
    let scope = format!("person:{person_id}");
    for key in [
        preferences::KEYBINDINGS,
        preferences::INSTANT_LAUNCH,
        preferences::LAUNCH_CHOICES,
    ] {
        if let Some(row) = app_settings::Entity::find_by_id(("host".to_owned(), key.to_owned()))
            .one(transaction)
            .await?
        {
            put_row(transaction, &scope, key, &row.value, &row.updated_at).await?;
        }
    }
    let activated: Vec<String> = provider::Entity::find()
        .filter(provider::Column::Activated.eq(true))
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| row.slug)
        .collect();
    let now: DateTimeUtc = std::time::SystemTime::now().into();
    let updated_at = now.to_rfc3339();
    put_row(
        transaction,
        &scope,
        preferences::PROVIDER_ACTIVATION,
        &serde_json::json!(activated).to_string(),
        &updated_at,
    )
    .await?;
    if let Some(global_default) = read_legacy_global_launch_default(transaction).await? {
        put_row(
            transaction,
            &scope,
            preferences::GLOBAL_LAUNCH_DEFAULT,
            &serde_json::json!({ "global_default": global_default }).to_string(),
            &updated_at,
        )
        .await?;
    }
    Ok(())
}

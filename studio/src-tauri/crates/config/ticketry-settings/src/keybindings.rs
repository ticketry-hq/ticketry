use sea_orm::ConnectionTrait;

use super::{
    entities::app_settings, AppSettingRepository, SettingKey, SettingScope,
    SettingsPersistenceError,
};

const KEYBINDING_SCOPE: &str = "host";
use crate::board_people::preferences;

pub async fn read(
    repository: &AppSettingRepository,
) -> Result<Option<app_settings::Model>, SettingsPersistenceError> {
    let (scope, key) = fixed_identity(&repository.database()).await?;
    let row = repository.get(&scope, &key).await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&row.value) else {
        return Ok(None);
    };
    Ok(Some(app_settings::Model {
        scope: row.scope.as_str().to_owned(),
        key: row.key.as_str().to_owned(),
        value: serde_json::to_string(&value)?,
        updated_at: row.updated_at,
    }))
}

pub(super) async fn fixed_identity(
    database: &impl ConnectionTrait,
) -> Result<(SettingScope, SettingKey), SettingsPersistenceError> {
    preferences::fixed_identity(database, KEYBINDING_SCOPE, preferences::KEYBINDINGS).await
}

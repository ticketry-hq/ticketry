//! The user's setup decision for the user-level Claude and Codex `ticketry`
//! MCP entries. Desktop startup may register or repair those entries only
//! after an explicit acceptance; an absent or unreadable row means undecided.

use sea_orm::{DatabaseConnection, EntityTrait};
use serde::{Deserialize, Serialize};

use super::{
    entities::app_settings, AppSettingRepository, SettingKey, SettingScope,
    SettingsPersistenceError,
};

const GLOBAL_MCP_SETUP_SCOPE: &str = "host";
const GLOBAL_MCP_SETUP_KEY: &str = "global_mcp_setup";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlobalMcpSetupDecision {
    Accepted,
    Skipped,
}

impl GlobalMcpSetupDecision {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "accepted" => Some(Self::Accepted),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct StoredDecision {
    pub(super) decision: GlobalMcpSetupDecision,
}

pub(super) async fn read(
    repository: &AppSettingRepository,
) -> Result<Option<app_settings::Model>, SettingsPersistenceError> {
    let row = repository.get(&scope()?, &key()?).await?;
    let Some(row) = row else {
        return Ok(None);
    };
    if serde_json::from_str::<StoredDecision>(&row.value).is_err() {
        return Ok(None);
    }
    Ok(Some(app_settings::Model {
        scope: row.scope.as_str().to_owned(),
        key: row.key.as_str().to_owned(),
        value: row.value,
        updated_at: row.updated_at,
    }))
}

/// The persisted decision, or `None` while the user has not chosen.
pub async fn load(
    database: &DatabaseConnection,
) -> Result<Option<GlobalMcpSetupDecision>, sea_orm::DbErr> {
    let row = app_settings::Entity::find_by_id((
        GLOBAL_MCP_SETUP_SCOPE.to_owned(),
        GLOBAL_MCP_SETUP_KEY.to_owned(),
    ))
    .one(database)
    .await?;
    Ok(row
        .and_then(|row| serde_json::from_str::<StoredDecision>(&row.value).ok())
        .map(|stored| stored.decision))
}

pub(super) fn fixed_identity() -> Result<(SettingScope, SettingKey), SettingsPersistenceError> {
    Ok((scope()?, key()?))
}

fn scope() -> Result<SettingScope, SettingsPersistenceError> {
    SettingScope::new(GLOBAL_MCP_SETUP_SCOPE)
}

fn key() -> Result<SettingKey, SettingsPersistenceError> {
    SettingKey::new(GLOBAL_MCP_SETUP_KEY)
}

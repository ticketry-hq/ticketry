use sea_orm::{ConnectionTrait, DatabaseConnection, EntityTrait};
use serde::{Deserialize, Serialize};

use super::{
    entities::app_settings, AppSettingRepository, SettingKey, SettingScope,
    SettingsPersistenceError,
};

const INSTANT_SCOPE: &str = "host";
use crate::board_people::preferences;
pub const MAX_INITIAL_PROMPT_CHARACTERS: usize = 8_000;
/// The hosts a new Conversation may default to. These are `RunHostKind`'s
/// stored names; ticketry-settings is config tier and cannot name that type,
/// so a tier test in ticketry-launch keeps the two lists equal.
const DEFAULT_HOST_VALUES: [&str; 2] = ["terminal", "t3_thread"];

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstantLaunchSettings {
    pub initial_prompt: String,
    pub auto_close: bool,
    /// Where a new agent runs when the person does not choose: `terminal`
    /// or `t3_thread`. Rows written before it existed read `terminal`. The
    /// frontend reads it for Conversations; ticket runs resolve it in Rust
    /// (ticketry-launch `resolve_ticket_host`), only while a chat host is
    /// installed.
    #[serde(default = "default_host")]
    pub default_host: String,
}

impl Default for InstantLaunchSettings {
    fn default() -> Self {
        Self {
            initial_prompt: String::new(),
            auto_close: false,
            default_host: default_host(),
        }
    }
}

impl InstantLaunchSettings {
    /// `None` for a prompt over the limit or a host outside the allowlist.
    pub fn new(initial_prompt: String, auto_close: bool, default_host: String) -> Option<Self> {
        (initial_prompt.chars().count() <= MAX_INITIAL_PROMPT_CHARACTERS
            && DEFAULT_HOST_VALUES.contains(&default_host.as_str()))
        .then_some(Self {
            initial_prompt,
            auto_close,
            default_host,
        })
    }

    fn validated(self) -> Option<Self> {
        Self::new(self.initial_prompt, self.auto_close, self.default_host)
    }
}

fn default_host() -> String {
    DEFAULT_HOST_VALUES[0].to_owned()
}

/// The stored setting row's value, if it parses and passes `new()`.
pub(crate) fn decode(value: &str) -> Option<InstantLaunchSettings> {
    serde_json::from_str::<InstantLaunchSettings>(value)
        .ok()
        .and_then(InstantLaunchSettings::validated)
}

pub async fn read(
    repository: &AppSettingRepository,
) -> Result<Option<app_settings::Model>, SettingsPersistenceError> {
    let (scope, key) = fixed_identity(&repository.database()).await?;
    let row = repository.get(&scope, &key).await?;
    let Some(row) = row else {
        return Ok(None);
    };
    if decode(&row.value).is_none() {
        return Ok(None);
    }
    Ok(Some(app_settings::Model {
        scope: row.scope.as_str().to_owned(),
        key: row.key.as_str().to_owned(),
        value: row.value,
        updated_at: row.updated_at,
    }))
}

pub async fn load(database: &DatabaseConnection) -> Result<InstantLaunchSettings, sea_orm::DbErr> {
    let (scope, key) = fixed_identity(database)
        .await
        .map_err(|error| sea_orm::DbErr::Custom(error.to_string()))?;
    let row =
        app_settings::Entity::find_by_id((scope.as_str().to_owned(), key.as_str().to_owned()))
            .one(database)
            .await?;
    Ok(row.and_then(|row| decode(&row.value)).unwrap_or_default())
}

pub async fn load_for_person(
    database: &impl ConnectionTrait, person_id: &str,
) -> Result<InstantLaunchSettings, sea_orm::DbErr> {
    let row = app_settings::Entity::find_by_id((
        format!("person:{person_id}"), preferences::INSTANT_LAUNCH.to_owned(),
    )).one(database).await?;
    Ok(row.and_then(|row| decode(&row.value)).unwrap_or_default())
}

pub(super) async fn fixed_identity(
    database: &impl ConnectionTrait,
) -> Result<(SettingScope, SettingKey), SettingsPersistenceError> {
    preferences::fixed_identity(database, INSTANT_SCOPE, preferences::INSTANT_LAUNCH).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_written_before_default_host_reads_terminal() {
        let settings = decode(r#"{"initial_prompt":"Keep it small.","auto_close":true}"#)
            .expect("an old row stays valid");
        assert_eq!(settings.default_host, "terminal");
        assert_eq!(settings.initial_prompt, "Keep it small.");
        assert!(settings.auto_close);
    }

    #[test]
    fn a_chat_default_round_trips() {
        let settings =
            InstantLaunchSettings::new(String::new(), false, "t3_thread".to_owned()).unwrap();
        let encoded = serde_json::to_string(&settings).unwrap();
        assert!(encoded.contains(r#""default_host":"t3_thread""#));
        assert_eq!(decode(&encoded), Some(settings));
    }

    #[test]
    fn a_host_outside_the_allowlist_is_refused() {
        assert_eq!(
            InstantLaunchSettings::new(String::new(), false, "chat".to_owned()),
            None
        );
        assert_eq!(
            decode(r#"{"initial_prompt":"","auto_close":false,"default_host":"chat"}"#),
            None
        );
    }

    #[test]
    fn the_fallback_setting_is_valid_and_runs_in_a_terminal() {
        let fallback = InstantLaunchSettings::default();
        assert_eq!(fallback.default_host, "terminal");
        assert_eq!(fallback.clone().validated(), Some(fallback));
    }
}

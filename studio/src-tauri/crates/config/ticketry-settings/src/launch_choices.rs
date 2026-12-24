//! The models, accounts and Macs a Person picked for their agents.
//!
//! One preference row per Person holds every saved choice: per ticket, which
//! also covers the tickets under it, and per workflow stage. Each field is
//! separate, so a stage can fix the Mac and still follow the default model.
//! A run's own choice is never stored here.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, DbErr, EntityTrait};
use serde::{Deserialize, Serialize};

use crate::{
    board_people::preferences::{self, LAUNCH_CHOICES},
    entities::app_settings,
    SettingsPersistenceError,
};

/// The providers a person can pick for an agent, by Ticketry's slug.
const PICKABLE_PROVIDERS: [&str; 3] = ["claude", "codex", "agy"];
const HOSTS: [&str; 2] = ["terminal", "t3_thread"];
const MAX_TEXT: usize = 255;
const MAX_ENTRIES: usize = 5_000;
const MAX_FAVORITES: usize = 200;

/// One signed-in account of a provider. Two Macs give the same account
/// different ids, so the name is what carries across.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchAccount {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

/// A model a person picked, with the account it runs on.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchChoice {
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<LaunchAccount>,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
}

impl LaunchChoice {
    /// Whether every value is one a launch can carry.
    pub fn is_valid(&self) -> bool {
        PICKABLE_PROVIDERS.contains(&self.provider.as_str())
            && valid_text(&self.model)
            && self.reasoning.as_deref().is_none_or(valid_text)
            && self.account.as_ref().is_none_or(|account| {
                valid_text(&account.name) && account.id.as_deref().is_none_or(valid_text)
            })
    }
}

/// What one ticket or stage saved. An absent field follows the next level up.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedLaunch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<LaunchChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

impl SavedLaunch {
    fn is_valid(&self) -> bool {
        self.choice.as_ref().is_none_or(LaunchChoice::is_valid)
            && self.mac_id.as_deref().is_none_or(valid_text)
            && self
                .host
                .as_deref()
                .is_none_or(|host| HOSTS.contains(&host))
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Fills what `self` leaves open from `next`.
    fn or(self, next: Option<&Self>) -> Self {
        let Some(next) = next else { return self };
        Self {
            choice: self.choice.or_else(|| next.choice.clone()),
            mac_id: self.mac_id.or_else(|| next.mac_id.clone()),
            host: self.host.or_else(|| next.host.clone()),
        }
    }
}

/// A starred model, whichever account it runs on.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FavoriteModel {
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchChoices {
    #[serde(default)]
    pub tickets: BTreeMap<String, SavedLaunch>,
    #[serde(default)]
    pub stages: BTreeMap<String, SavedLaunch>,
    /// `None` until the person stars or unstars one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorites: Option<Vec<FavoriteModel>>,
}

impl LaunchChoices {
    /// The choice for a ticket: its own, then its closest ancestor's, then
    /// its stage's. `lineage` starts at the ticket and walks up.
    pub fn resolve(&self, lineage: &[String], issue_type_id: &str, state_id: &str) -> SavedLaunch {
        lineage
            .iter()
            .map(|id| self.tickets.get(&compact(id)))
            .chain(std::iter::once(
                self.stages.get(&stage_key(issue_type_id, state_id)),
            ))
            .fold(SavedLaunch::default(), SavedLaunch::or)
    }

    /// Applies one authored change. `None` for a target or value that is not
    /// one of the shapes the preference holds.
    pub(crate) fn with(mut self, target: &str, value: serde_json::Value) -> Option<Self> {
        if target == "favorites" {
            let favorites = serde_json::from_value::<Vec<FavoriteModel>>(value).ok()?;
            let valid = favorites.len() <= MAX_FAVORITES
                && favorites.iter().all(|favorite| {
                    PICKABLE_PROVIDERS.contains(&favorite.provider.as_str())
                        && valid_text(&favorite.model)
                });
            self.favorites = valid.then_some(Some(favorites))?;
            return Some(self);
        }
        let saved = serde_json::from_value::<Option<SavedLaunch>>(value)
            .ok()?
            .filter(|saved| !saved.is_empty());
        if saved.as_ref().is_some_and(|saved| !saved.is_valid()) {
            return None;
        }
        let (entries, key) = if let Some(id) = target.strip_prefix("ticket:") {
            (&mut self.tickets, valid_id(id)?)
        } else {
            let (issue_type, state) = target.strip_prefix("stage:")?.split_once(':')?;
            let key = format!("{}:{}", valid_id(issue_type)?, valid_id(state)?);
            (&mut self.stages, key)
        };
        match saved {
            Some(saved) if entries.len() < MAX_ENTRIES || entries.contains_key(&key) => {
                entries.insert(key, saved);
            }
            Some(_) => return None,
            None => {
                entries.remove(&key);
            }
        }
        Some(self)
    }
}

pub(super) async fn identity(
    database: &impl ConnectionTrait,
) -> Result<(String, String), SettingsPersistenceError> {
    let (scope, key) = preferences::fixed_identity(database, "host", LAUNCH_CHOICES).await?;
    Ok((scope.as_str().to_owned(), key.as_str().to_owned()))
}

pub(super) async fn read(
    database: &impl ConnectionTrait,
) -> Result<Option<app_settings::Model>, SettingsPersistenceError> {
    Ok(app_settings::Entity::find_by_id(identity(database).await?)
        .one(database)
        .await?)
}

/// The saved choices of `person_id`, or of this Mac's own Person.
pub async fn load(
    database: &impl ConnectionTrait,
    person_id: Option<&str>,
) -> Result<LaunchChoices, DbErr> {
    let key = match person_id {
        Some(person) => (format!("person:{person}"), LAUNCH_CHOICES.to_owned()),
        None => identity(database)
            .await
            .map_err(|error| DbErr::Custom(error.to_string()))?,
    };
    let row = app_settings::Entity::find_by_id(key).one(database).await?;
    Ok(row.map(|row| decode(&row.value)).unwrap_or_default())
}

/// A row this build cannot read is treated as no choices.
pub(super) fn decode(value: &str) -> LaunchChoices {
    serde_json::from_str(value).unwrap_or_default()
}

fn stage_key(issue_type_id: &str, state_id: &str) -> String {
    format!("{}:{}", compact(issue_type_id), compact(state_id))
}

fn compact(id: &str) -> String {
    id.replace('-', "").to_ascii_lowercase()
}

fn valid_id(id: &str) -> Option<String> {
    uuid::Uuid::parse_str(id)
        .ok()
        .map(|id| id.simple().to_string())
}

fn valid_text(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= MAX_TEXT && !value.chars().any(char::is_control)
}

#[cfg(test)]
#[path = "launch_choices_tests.rs"]
mod tests;

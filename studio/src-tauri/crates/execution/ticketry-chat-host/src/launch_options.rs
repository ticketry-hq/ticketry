//! The accounts and models this Mac can start an agent with, as T3 Code lists
//! them. Ticketry's start box offers this list, here and on the other Macs of
//! the Board; it never carries an account's email or any credential.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ticketry_settings::LaunchAccount;

use crate::orchestration_commands::ProviderInstance;
use crate::provider_account::{account_ids, account_name, is_enabled, same_name};
use crate::run_servers::GET_SETTINGS;
use crate::{AttachedHost, LinkedPeerError};

/// The providers Ticketry starts, by its own slug, in the order they show.
const PROVIDERS: [(&str, ProviderInstance); 3] = [
    ("claude", ProviderInstance::ClaudeAgent),
    ("codex", ProviderInstance::Codex),
    ("agy", ProviderInstance::Antigravity),
];

/// One account and what it can run.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchAccountOptions {
    /// This Mac's T3 instance id. Another Mac's differs; names are shared.
    pub id: String,
    pub provider: String,
    pub name: String,
    pub enabled: bool,
    pub signed_in: bool,
    pub models: Vec<LaunchModelOption>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchModelOption {
    pub slug: String,
    pub name: String,
    /// Other names for it, such as `opus`.
    pub aliases: Vec<String>,
    pub is_default: bool,
    /// An older model, or one the person hid in T3 Code.
    pub is_hidden: bool,
    pub efforts: Vec<LaunchEffortOption>,
    pub default_effort: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchEffortOption {
    pub id: String,
    pub label: String,
}

/// The accounts, and the `(provider, model)` pairs starred in T3 Code.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Listing {
    pub(crate) accounts: Vec<LaunchAccountOptions>,
    pub(crate) favorites: Vec<(String, String)>,
}

impl AttachedHost {
    /// What this Mac's T3 Code can run now, and the `(provider, model)` pairs
    /// starred there.
    pub async fn local_launch_options(
        &self,
    ) -> Result<(Vec<LaunchAccountOptions>, Vec<(String, String)>), LinkedPeerError> {
        let rpc = self.open_local_rpc().await?;
        let settings = rpc
            .call(GET_SETTINGS, json!({}))
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        let config = rpc
            .call("server.getConfig", json!({}))
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        let listing = listing(&settings, &config);
        Ok((listing.accounts, listing.favorites))
    }
}

impl LaunchAccountOptions {
    pub fn usable(&self) -> bool {
        self.enabled && self.signed_in
    }

    /// The account `chosen` names among one Mac's. Its id settles it there;
    /// on another Mac, where ids differ, the name does.
    pub fn find<'a>(
        accounts: &'a [Self],
        provider: &str,
        chosen: &LaunchAccount,
    ) -> Option<&'a Self> {
        let of_provider = || {
            accounts
                .iter()
                .filter(|account| account.provider == provider)
        };
        of_provider()
            .find(|account| chosen.id.as_deref() == Some(account.id.as_str()))
            .or_else(|| of_provider().find(|account| same_name(&account.name, &chosen.name)))
    }

    pub fn has_model(&self, model: &str) -> bool {
        self.models
            .iter()
            .any(|offered| offered.slug == model || offered.aliases.iter().any(|a| a == model))
    }
}

pub(crate) fn listing(settings: &Value, config: &Value) -> Listing {
    let mut accounts = Vec::new();
    for (slug, provider) in PROVIDERS {
        for id in account_ids(settings, provider) {
            let Some(fact) = provider_fact(config, id) else {
                continue;
            };
            if fact["installed"] == Value::Bool(false) {
                continue;
            }
            accounts.push(LaunchAccountOptions {
                id: id.to_owned(),
                provider: slug.to_owned(),
                name: account_name(settings, provider, id),
                enabled: is_enabled(settings, None, id) && fact["enabled"] != Value::Bool(false),
                signed_in: fact["auth"]["status"] == "authenticated"
                    && matches!(fact["status"].as_str(), Some("ready" | "warning")),
                models: models(settings, provider, id, fact),
            });
        }
    }
    let favorites = items(&settings["favorites"])
        .filter_map(|favorite| {
            let instance = favorite["provider"].as_str()?;
            let (slug, _) = PROVIDERS
                .into_iter()
                .find(|(_, provider)| account_ids(settings, *provider).any(|id| id == instance))?;
            Some((slug.to_owned(), favorite["model"].as_str()?.to_owned()))
        })
        .collect();
    Listing {
        accounts,
        favorites,
    }
}

fn provider_fact<'a>(config: &'a Value, id: &str) -> Option<&'a Value> {
    items(&config["providers"]).find(|fact| fact["instanceId"] == id)
}

fn models(
    settings: &Value,
    provider: ProviderInstance,
    id: &str,
    fact: &Value,
) -> Vec<LaunchModelOption> {
    // An account without its own preferences follows its driver's.
    let preferences = &settings["providerModelPreferences"];
    let preferences = preferences
        .get(id)
        .or_else(|| preferences.get(provider.as_str()))
        .unwrap_or(&Value::Null);
    let hidden: Vec<_> = strings(&preferences["hiddenModels"]).collect();
    let order: Vec<_> = strings(&preferences["modelOrder"]).collect();
    let mut models: Vec<_> = items(&fact["models"])
        .filter_map(|model| {
            let slug = model["slug"].as_str()?;
            let (efforts, default_effort) = efforts(provider, model);
            Some(LaunchModelOption {
                slug: slug.to_owned(),
                name: model["name"].as_str().unwrap_or(slug).to_owned(),
                aliases: strings(&model["aliases"]).map(str::to_owned).collect(),
                is_default: model["isDefault"] == Value::Bool(true),
                is_hidden: model["isLegacy"] == Value::Bool(true) || hidden.contains(&slug),
                efforts,
                default_effort,
            })
        })
        .collect();
    // Stable: a model the person never placed keeps T3's own order, last.
    models.sort_by_key(|model| {
        order
            .iter()
            .position(|slug| *slug == model.slug)
            .unwrap_or(usize::MAX)
    });
    models
}

fn efforts(provider: ProviderInstance, model: &Value) -> (Vec<LaunchEffortOption>, Option<String>) {
    let Some(descriptor) = items(&model["capabilities"]["optionDescriptors"])
        .find(|descriptor| descriptor["id"] == provider.effort_option())
    else {
        return (Vec::new(), None);
    };
    let mut default = None;
    let options = items(&descriptor["options"])
        .filter_map(|option| {
            let id = option["id"].as_str()?;
            if option["isDefault"] == Value::Bool(true) {
                default = Some(id.to_owned());
            }
            Some(LaunchEffortOption {
                id: id.to_owned(),
                label: option["label"].as_str().unwrap_or(id).to_owned(),
            })
        })
        .collect();
    (options, default)
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    items(value).filter_map(Value::as_str)
}

#[cfg(test)]
#[path = "launch_options_tests.rs"]
mod tests;

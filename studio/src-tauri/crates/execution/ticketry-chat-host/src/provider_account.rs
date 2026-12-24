//! Picks the T3 provider instance (the signed-in account) a chat runs on.
//!
//! A Ticketry launch names a provider, claude or codex; T3 may hold several
//! instances of its driver, any of them turned off for the whole server or
//! for one project, and refuses a launch on one that is off. This follows T3
//! 0.1.17's own rule: the driver's default instance first, then the others
//! in settings order, taking the first that is on. A project's switch
//! overrides the instance's own.

use serde_json::{json, Value};
use ticketry_settings::LaunchAccount;

use crate::orchestration_commands::ProviderInstance;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_servers::GET_SETTINGS;

/// Why no account was picked.
#[derive(Debug)]
pub(crate) enum AccountError {
    /// Every account of the provider is turned off for the project.
    AllOff(String),
    /// The account the launch chose is not on this Mac, or is turned off.
    ChosenUnavailable(String),
    /// T3 did not answer; the launch may be tried again.
    Transport(RpcError),
}

/// The instance a launch in `project` runs on: the account it chose, or the
/// first one that is on. A chosen account is never swapped for another. When
/// T3 refuses the settings read, an unchosen launch uses the driver's default
/// instance and T3 decides.
pub(crate) async fn account_for(
    connection: &RpcConnection,
    project: &str,
    provider: ProviderInstance,
    chosen: Option<&LaunchAccount>,
) -> Result<String, AccountError> {
    let settings = match connection.call(GET_SETTINGS, json!({})).await {
        Ok(settings) => settings,
        Err(RpcError::Rejected { .. }) if chosen.is_none() => {
            return Ok(provider.as_str().to_owned())
        }
        Err(RpcError::Rejected { message, .. }) => {
            return Err(AccountError::ChosenUnavailable(message))
        }
        Err(error) => return Err(AccountError::Transport(error)),
    };
    if let Some(chosen) = chosen {
        return chosen_account(&settings, Some(project), provider, chosen).ok_or_else(|| {
            AccountError::ChosenUnavailable(format!(
                "The {} account \u{201c}{}\u{201d} is not on this Mac, or is turned off in \
                 T3 Code. Choose another model or turn the account on.",
                provider.label(),
                chosen.name,
            ))
        });
    }
    enabled_account(&settings, Some(project), provider).ok_or_else(|| {
        let name = provider.label();
        AccountError::AllOff(format!(
            "Every {name} account is turned off in T3 Code for this folder. \
             Turn one on in T3 Code's provider settings, then try again."
        ))
    })
}

/// The first enabled instance of `provider`'s driver in T3's `settings`.
pub(crate) fn enabled_account(
    settings: &Value,
    project: Option<&str>,
    provider: ProviderInstance,
) -> Option<String> {
    account_ids(settings, provider)
        .find(|id| is_enabled(settings, project, id))
        .map(str::to_owned)
}

/// The chosen account's instance in T3's `settings`, if it is on. Instance ids
/// differ between Macs while the names people gave their accounts match, so
/// the name is tried when the id is not this Mac's.
pub(crate) fn chosen_account(
    settings: &Value,
    project: Option<&str>,
    provider: ProviderInstance,
    chosen: &LaunchAccount,
) -> Option<String> {
    // An id this Mac has settles it: a namesake is a different account.
    let id = chosen
        .id
        .as_deref()
        .filter(|id| account_ids(settings, provider).any(|known| known == *id))
        .or_else(|| {
            account_ids(settings, provider)
                .find(|id| same_name(&account_name(settings, provider, id), &chosen.name))
        })?;
    is_enabled(settings, project, id).then(|| id.to_owned())
}

/// Every instance of `provider`'s driver, the default one first.
pub(crate) fn account_ids(
    settings: &Value,
    provider: ProviderInstance,
) -> impl Iterator<Item = &str> {
    let default = provider.as_str();
    let others = settings["providerInstances"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(move |(id, instance)| id.as_str() != default && instance["driver"] == default)
        .map(|(id, _)| id.as_str());
    std::iter::once(default).chain(others)
}

/// The name the person gave the account, else the provider's for the default
/// one and the id for any other, so two accounts never share a name unasked.
pub(crate) fn account_name(settings: &Value, provider: ProviderInstance, id: &str) -> String {
    settings["providerInstances"][id]["displayName"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(if id == provider.as_str() {
            provider.label()
        } else {
            id
        })
        .to_owned()
}

pub(crate) fn same_name(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// Whether T3 would run `id` in `project`. An instance is on unless it says
/// otherwise, and a default instance T3 has no entry for is on.
pub(crate) fn is_enabled(settings: &Value, project: Option<&str>, id: &str) -> bool {
    let switch = project.and_then(|project| {
        settings["projectSettingsOverrides"][project]["providerInstances"][id]["enabled"].as_bool()
    });
    let instance = &settings["providerInstances"][id];
    switch.unwrap_or_else(|| {
        instance["enabled"] != Value::Bool(false)
            && instance["config"]["enabled"] != Value::Bool(false)
    })
}

#[cfg(test)]
#[path = "provider_account_tests.rs"]
mod tests;

//! Picks the T3 provider instance (the signed-in account) a chat runs on.
//!
//! A Ticketry launch names a provider, claude or codex; T3 may hold several
//! instances of its driver, any of them turned off for the whole server or
//! for one project, and refuses a launch on one that is off. This follows T3
//! 0.1.17's own rule: the driver's default instance first, then the others
//! in settings order, taking the first that is on. A project's switch
//! overrides the instance's own.

use serde_json::{json, Value};

use crate::orchestration_commands::ProviderInstance;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_servers::GET_SETTINGS;

/// Why no account was picked.
#[derive(Debug)]
pub(crate) enum AccountError {
    /// Every account of the provider is turned off for the project.
    AllOff(String),
    /// T3 did not answer; the launch may be tried again.
    Transport(RpcError),
}

/// The instance a launch in `project` runs on. When T3 refuses the settings
/// read, the driver's default instance is used and T3 decides.
pub(crate) async fn account_for(
    connection: &RpcConnection,
    project: &str,
    provider: ProviderInstance,
) -> Result<String, AccountError> {
    let settings = match connection.call(GET_SETTINGS, json!({})).await {
        Ok(settings) => settings,
        Err(RpcError::Rejected { .. }) => return Ok(provider.as_str().to_owned()),
        Err(error) => return Err(AccountError::Transport(error)),
    };
    enabled_account(&settings, Some(project), provider).ok_or_else(|| {
        let name = match provider {
            ProviderInstance::ClaudeAgent => "Claude",
            ProviderInstance::Codex => "Codex",
        };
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
    let default = provider.as_str();
    let others = settings["providerInstances"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, instance)| id.as_str() != default && instance["driver"] == default)
        .map(|(id, _)| id.as_str());
    std::iter::once(default)
        .chain(others)
        .find(|id| is_enabled(settings, project, id))
        .map(str::to_owned)
}

/// Whether T3 would run `id` in `project`. An instance is on unless it says
/// otherwise, and a default instance T3 has no entry for is on.
fn is_enabled(settings: &Value, project: Option<&str>, id: &str) -> bool {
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

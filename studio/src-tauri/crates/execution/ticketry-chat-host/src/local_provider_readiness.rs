//! The selected local T3 provider instance used to admit a remote Board launch.

use serde::Deserialize;
use serde_json::json;

use crate::model_selection::provider_instance;
use crate::provider_account::enabled_account;
use crate::rpc_connection::RpcConnection;
use crate::run_servers::GET_SETTINGS;
use crate::{AttachedHost, ChatEndpoint, LinkedPeerError};

#[derive(Deserialize)]
struct ProviderConfig {
    providers: Vec<ProviderFact>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderFact {
    instance_id: String,
    installed: bool,
    enabled: bool,
    status: String,
    auth: ProviderAuth,
}

#[derive(Deserialize)]
struct ProviderAuth {
    status: String,
}

impl AttachedHost {
    /// A connection to the T3 server on this Mac, never another one.
    pub(crate) async fn open_local_rpc(&self) -> Result<RpcConnection, LinkedPeerError> {
        let endpoint = self
            .endpoint()
            .ok_or(LinkedPeerError::AttachedHostUnavailable)?;
        if endpoint.loopback_http_port().is_none() {
            return Err(LinkedPeerError::AttachedHostUnavailable);
        }
        let (rpc, verified) = self.open_peer_rpc().await?;
        if !std::sync::Arc::ptr_eq(&endpoint, &verified) {
            return Err(LinkedPeerError::AttachedHostUnavailable);
        }
        Ok(rpc)
    }

    /// Read the provider instance a Ticketry chat would use on this Mac. No
    /// project is known yet, so a project's own switches are not considered.
    /// The reply contains local configuration. Keep only readiness facts.
    pub async fn local_provider_signed_in(&self, provider: &str) -> Result<bool, LinkedPeerError> {
        let Some(provider) = provider_instance(provider) else {
            return Ok(false);
        };
        let rpc = self.open_local_rpc().await?;
        let settings = rpc
            .call(GET_SETTINGS, json!({}))
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        let Some(account) = enabled_account(&settings, None, provider) else {
            return Ok(false);
        };
        let reply = rpc
            .call("server.getConfig", json!({}))
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        let config: ProviderConfig =
            serde_json::from_value(reply).map_err(|_| LinkedPeerError::Unreadable)?;
        Ok(config.signed_in(&account))
    }
}

impl ProviderConfig {
    fn signed_in(&self, provider: &str) -> bool {
        self.providers.iter().any(|fact| {
            fact.instance_id == provider
                && fact.installed
                && fact.enabled
                && matches!(fact.status.as_str(), "ready" | "warning")
                && fact.auth.status == "authenticated"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_the_exact_enabled_signed_in_instance() {
        let config: ProviderConfig = serde_json::from_value(json!({
            "providers": [
                {"instanceId":"claudeAgent","installed":true,"enabled":false,"status":"disabled","auth":{"status":"authenticated"}},
                {"instanceId":"codex","installed":true,"enabled":true,"status":"warning","auth":{"status":"authenticated"}},
                {"instanceId":"other-codex","installed":true,"enabled":true,"status":"ready","auth":{"status":"unknown"}}
            ]
        })).unwrap();
        assert!(config.signed_in("codex"));
        assert!(!config.signed_in("claudeAgent"));
        assert!(!config.signed_in("other-codex"));
    }
}

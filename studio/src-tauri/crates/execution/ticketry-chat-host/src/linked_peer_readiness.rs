//! Read-only prerequisites published by this Mac's own T3 Code.

use serde::Deserialize;
use serde_json::json;

use crate::attached_auth_http::{read_session_grants_on_origin, AuthCallError};
use crate::attached_host::AttachedHost;
use crate::chat_endpoint::ChatEndpoint;
use crate::linked_peer::LinkedPeerError;

/// Facts from the attached server and its current session. A missing field
/// means T3 Code did not report the fact.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LinkedPeerReadiness {
    pub linked_environments_enabled: Option<bool>,
    pub session_has_access_write: Option<bool>,
    pub session_has_terminal_operate: Option<bool>,
    /// T3 Code's Preview tunnel switch. Other Macs reach this Mac's Board
    /// listener through it.
    pub preview_tunnel_enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkSettings {
    linked_environments_enabled: Option<bool>,
    enable_preview_tunnel: Option<bool>,
}

impl AttachedHost {
    /// Reads local prerequisites without asking T3 Code to mint a pairing.
    /// The peer's reverse link and Preview setting are outside this session;
    /// the peer reports those over the Board command link.
    pub async fn linked_peer_readiness(&self) -> Result<LinkedPeerReadiness, LinkedPeerError> {
        let (rpc, endpoint) = self.open_peer_rpc().await?;
        let bearer = endpoint.bearer_token();
        let grants = match read_session_grants_on_origin(endpoint.origin(), &bearer).await {
            Ok(grant) => grant,
            Err(AuthCallError::Unauthorized) => {
                self.report_auth_expired(&bearer);
                return Err(LinkedPeerError::AttachedSignInExpired);
            }
            Err(_) => return Err(LinkedPeerError::RpcFailed),
        };

        let settings = rpc
            .call("server.getSettings", json!({}))
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        let settings: LinkSettings =
            serde_json::from_value(settings).map_err(|_| LinkedPeerError::Unreadable)?;
        Ok(LinkedPeerReadiness {
            linked_environments_enabled: settings.linked_environments_enabled,
            session_has_access_write: grants.has_access_write,
            session_has_terminal_operate: grants.has_terminal_operate,
            preview_tunnel_enabled: settings.enable_preview_tunnel,
        })
    }
}

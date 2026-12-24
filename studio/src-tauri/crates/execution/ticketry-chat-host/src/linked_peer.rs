//! T3's existing peer links and the one-shot authentication for a Preview dial.

use std::fmt;
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::sync::Arc;

use reqwest::Url;
use serde::Deserialize;
use serde_json::json;

use crate::attached_auth_http::{DescriptorRead, exchange_linked_peer, read_descriptor_on_origin};
use crate::attached_host::AttachedHost;
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::pin::T3_PIN;
use crate::preview_dial::LinkedPeerTunnelTickets;
use crate::rpc_connection::{RpcConnection, RpcError, RpcTiming};
use crate::secret::BearerToken;
use crate::ws_ticket::{TicketError, TicketPurpose, mint_ticket_on_origin};

const PREVIEW_SCOPE: &str = "terminal:operate";

/// Facts returned by this Mac's T3 Code about one linked environment.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedPeer {
    pub environment_id: String,
    pub label: String,
    pub access: String,
    pub status: String,
}

/// Why a linked peer could not be reached or authenticated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedPeerError {
    AttachedHostUnavailable,
    AttachedSignInExpired,
    RpcFailed,
    Unreadable,
    FullAccessRequired,
    IncompatibleProtocol,
    PairingRefused,
    Unreachable,
    EnvironmentMismatch,
    ExchangeFailed,
    TicketFailed,
    PreviewDisabled,
    NoBoardListener,
    TunnelPortRefused,
    TunnelFailed,
    TunnelTimedOut,
}

impl fmt::Display for LinkedPeerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::AttachedHostUnavailable => "this Mac's T3 Code connection is unavailable",
            Self::AttachedSignInExpired => "this Mac's T3 Code sign-in has expired",
            Self::RpcFailed => "this Mac's T3 Code could not complete the linked-peer request",
            Self::Unreadable => "T3 Code returned an unreadable linked-peer reply",
            Self::FullAccessRequired => "the T3 Code link requires Full access",
            Self::IncompatibleProtocol => "the linked T3 Code uses an incompatible protocol",
            Self::PairingRefused => "T3 Code refused linked-peer pairing",
            Self::Unreachable => "the linked T3 Code could not be reached",
            Self::EnvironmentMismatch => "the linked T3 Code identity could not be verified",
            Self::ExchangeFailed => "the linked T3 Code did not grant the Preview permission",
            Self::TicketFailed => "the linked T3 Code did not issue distinct RPC and media tickets",
            Self::PreviewDisabled => "Enable the Preview tunnel in T3 Code on the other Mac.",
            Self::NoBoardListener => {
                "The other Mac’s Board listener did not answer. Check that Ticketry is running and sharing is on."
            }
            Self::TunnelPortRefused => "the port is reserved and cannot receive a Board link",
            Self::TunnelFailed => "the linked T3 Code Preview connection failed",
            Self::TunnelTimedOut => "the linked T3 Code Preview connection timed out",
        };
        f.write_str(message)
    }
}

impl std::error::Error for LinkedPeerError {}

#[derive(Deserialize)]
struct PeerList {
    links: Vec<LinkedPeer>,
}

#[derive(Deserialize)]
struct PeerRouteList {
    links: Vec<PeerRoutes>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeerRoutes {
    environment_id: String,
    #[serde(default)]
    urls: Vec<String>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum PairClientReply {
    Credential {
        #[serde(rename = "environmentId")]
        environment_id: String,
        credential: BearerToken,
        urls: Vec<String>,
    },
    Unsupported {
        reason: String,
    },
}

impl AttachedHost {
    /// Reads this Mac's existing links via its authenticated T3 connection.
    pub async fn linked_peers(&self) -> Result<Vec<LinkedPeer>, LinkedPeerError> {
        let (reply, _) = self.linked_peer_list_reply().await?;
        serde_json::from_value::<PeerList>(reply)
            .map(|result| result.links)
            .map_err(|_| LinkedPeerError::Unreadable)
    }

    pub(crate) async fn linked_peer_origins(
        &self,
        environment_id: &str,
    ) -> Result<Vec<String>, LinkedPeerError> {
        let (reply, local) = self.linked_peer_list_reply().await?;
        let routes: PeerRouteList =
            serde_json::from_value(reply).map_err(|_| LinkedPeerError::Unreadable)?;
        let peer = routes
            .links
            .into_iter()
            .find(|peer| peer.environment_id == environment_id)
            .ok_or(LinkedPeerError::Unreachable)?;
        Ok(peer
            .urls
            .iter()
            .filter_map(|url| secure_peer_origin(url))
            .filter(|origin| origin != local.origin())
            .collect())
    }

    async fn linked_peer_list_reply(
        &self,
    ) -> Result<(serde_json::Value, Arc<SupervisedEndpoint>), LinkedPeerError> {
        let (rpc, endpoint) = self.open_peer_rpc().await?;
        let reply = rpc
            .call("peerLinks.list", json!({}))
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        Ok((reply, endpoint))
    }

    /// Pairs for Preview only, on an origin that its own T3 Code returned
    /// and whose public descriptor confirms the expected linked environment.
    pub async fn pair_linked_peer(
        &self,
        environment_id: &str,
    ) -> Result<LinkedPeerSession, LinkedPeerError> {
        self.pair_linked_peer_scoped(environment_id, &[PREVIEW_SCOPE])
            .await
    }

    pub(crate) async fn pair_linked_peer_scoped(
        &self,
        environment_id: &str,
        scopes: &[&str],
    ) -> Result<LinkedPeerSession, LinkedPeerError> {
        let (rpc, endpoint) = self.open_peer_rpc().await?;
        let reply = rpc
            .call(
                "peerLinks.pairClient",
                json!({ "environmentId": environment_id }),
            )
            .await
            .map_err(|_| LinkedPeerError::RpcFailed)?;
        drop(rpc);
        redeem_peer_reply(
            reply,
            endpoint.origin(),
            environment_id,
            scopes,
            self.t3_code_ports(),
        )
        .await
    }

    pub(crate) async fn open_peer_rpc(
        &self,
    ) -> Result<(RpcConnection, Arc<SupervisedEndpoint>), LinkedPeerError> {
        let endpoint = self
            .endpoint()
            .ok_or(LinkedPeerError::AttachedHostUnavailable)?;
        let origin = endpoint.origin();
        verify_origin(origin, endpoint.environment_id())
            .await
            .map_err(|_| LinkedPeerError::AttachedHostUnavailable)?;
        let bearer = endpoint.bearer_token();
        let rpc = match mint_ticket_on_origin(origin, &bearer, TicketPurpose::Rpc).await {
            Ok(ticket) => {
                RpcConnection::open_with_ticket(origin, ticket, RpcTiming::default()).await
            }
            Err(TicketError::AuthExpired) => Err(RpcError::AuthExpired),
            Err(_) => Err(RpcError::Transport),
        };
        match rpc {
            Ok(rpc) => Ok((rpc, endpoint)),
            Err(RpcError::AuthExpired) => {
                self.report_auth_expired(&bearer);
                Err(LinkedPeerError::AttachedSignInExpired)
            }
            Err(_) => Err(LinkedPeerError::RpcFailed),
        }
    }
}

async fn redeem_peer_reply(
    reply: serde_json::Value,
    local_origin: &str,
    expected_environment: &str,
    scopes: &[&str],
    t3_code_ports: &RangeInclusive<u16>,
) -> Result<LinkedPeerSession, LinkedPeerError> {
    let reply = serde_json::from_value(reply).map_err(|_| LinkedPeerError::Unreadable)?;
    let (environment_id, credential, urls) = match reply {
        PairClientReply::Credential {
            environment_id,
            credential,
            urls,
        } => (environment_id, credential, urls),
        PairClientReply::Unsupported { reason } => {
            return Err(match reason.as_str() {
                "link_access" => LinkedPeerError::FullAccessRequired,
                "version" => LinkedPeerError::IncompatibleProtocol,
                "unreachable" => LinkedPeerError::Unreachable,
                _ => LinkedPeerError::PairingRefused,
            });
        }
    };
    if environment_id.is_empty() || environment_id != expected_environment {
        return Err(LinkedPeerError::EnvironmentMismatch);
    }
    if credential.is_empty() || urls.is_empty() {
        return Err(LinkedPeerError::Unreadable);
    }
    let mut refusal = LinkedPeerError::Unreachable;
    for candidate in urls {
        let Some(origin) = secure_peer_origin(&candidate).filter(|origin| origin != local_origin)
        else {
            continue;
        };
        match verify_origin(&origin, &environment_id).await {
            Ok(()) => {
                // The code may be spent even if its response is lost. Never
                // replay it at another address after attempting an exchange.
                let bearer = exchange_linked_peer(&origin, &credential, scopes)
                    .await
                    .map_err(|_| LinkedPeerError::ExchangeFailed)?;
                return Ok(LinkedPeerSession {
                    origin,
                    environment_id,
                    bearer,
                    t3_code_ports: t3_code_ports.clone(),
                });
            }
            Err(error) => refusal = error,
        }
    }
    Err(refusal)
}

fn secure_peer_origin(candidate: &str) -> Option<String> {
    let url = Url::parse(candidate).ok()?;
    let numeric_loopback = url
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback());
    ((url.scheme() == "https" || (url.scheme() == "http" && numeric_loopback))
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none())
    .then(|| url.origin().ascii_serialization())
}

pub(crate) async fn verify_origin(
    origin: &str,
    environment_id: &str,
) -> Result<(), LinkedPeerError> {
    match read_descriptor_on_origin(origin).await {
        DescriptorRead::Answered(descriptor) if descriptor.environment_id != environment_id => {
            Err(LinkedPeerError::EnvironmentMismatch)
        }
        DescriptorRead::Answered(descriptor)
            if descriptor.orchestration_protocol_version != T3_PIN.protocol =>
        {
            Err(LinkedPeerError::IncompatibleProtocol)
        }
        DescriptorRead::Answered(_) => Ok(()),
        DescriptorRead::NotT3 | DescriptorRead::NotAnswering => Err(LinkedPeerError::Unreachable),
    }
}

/// A scoped bearer tied to one verified environment and HTTP origin.
/// The bearer stays inside the chat-host crate.
pub struct LinkedPeerSession {
    pub(crate) origin: String,
    pub(crate) environment_id: String,
    pub(crate) bearer: BearerToken,
    pub(crate) t3_code_ports: RangeInclusive<u16>,
}

impl fmt::Debug for LinkedPeerSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinkedPeerSession").finish_non_exhaustive()
    }
}

impl LinkedPeerSession {
    /// Mints fresh, purpose-specific tickets for one attempt.
    pub async fn mint_tunnel_tickets(&self) -> Result<LinkedPeerTunnelTickets, LinkedPeerError> {
        verify_origin(&self.origin, &self.environment_id).await?;
        let rpc = mint_ticket_on_origin(&self.origin, &self.bearer, TicketPurpose::Rpc)
            .await
            .map_err(|_| LinkedPeerError::TicketFailed)?;
        let media = mint_ticket_on_origin(&self.origin, &self.bearer, TicketPurpose::Media)
            .await
            .map_err(|_| LinkedPeerError::TicketFailed)?;
        if rpc.expose_for_header() == media.expose_for_header() {
            return Err(LinkedPeerError::TicketFailed);
        }
        Ok(LinkedPeerTunnelTickets::new(
            self.origin.clone(),
            self.environment_id.clone(),
            rpc,
            media,
            self.t3_code_ports.clone(),
        ))
    }
}

#[cfg(test)]
#[path = "linked_peer_tests.rs"]
mod tests;

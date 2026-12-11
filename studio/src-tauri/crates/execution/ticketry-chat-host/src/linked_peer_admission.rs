use crate::attached_auth_http::{DescriptorRead, read_loopback_descriptor};
use crate::attached_host::AttachedHost;
use crate::chat_endpoint::ChatEndpoint;
use crate::linked_peer::LinkedPeerError;
use crate::pin::T3_PIN;
use crate::rpc_connection::{RpcConnection, RpcTiming};
use crate::secret::WsTicket;

impl AttachedHost {
    /// Verify an incoming Board link's one-shot RPC ticket on the configured
    /// attached T3 Code. Only the WebSocket upgrade is needed.
    pub async fn verify_board_link_ticket(&self, ticket: &str) -> Result<(), LinkedPeerError> {
        if ticket.is_empty() {
            return Err(LinkedPeerError::RpcFailed);
        }
        let endpoint = self
            .endpoint()
            .ok_or(LinkedPeerError::AttachedHostUnavailable)?;
        let origin = endpoint.origin();
        let port = endpoint
            .loopback_http_port()
            .ok_or(LinkedPeerError::AttachedHostUnavailable)?;

        match read_loopback_descriptor(port).await {
            DescriptorRead::Answered(descriptor)
                if descriptor.environment_id != endpoint.environment_id() =>
            {
                return Err(LinkedPeerError::EnvironmentMismatch);
            }
            DescriptorRead::Answered(descriptor)
                if descriptor.orchestration_protocol_version != T3_PIN.protocol =>
            {
                return Err(LinkedPeerError::IncompatibleProtocol);
            }
            DescriptorRead::Answered(_) => {}
            DescriptorRead::NotT3 | DescriptorRead::NotAnswering => {
                return Err(LinkedPeerError::Unreachable);
            }
        }
        // The ticket belongs to the incoming peer. Its refusal says nothing
        // about the local root sign-in.
        RpcConnection::open_with_ticket(
            origin,
            WsTicket::new(ticket.to_owned()),
            RpcTiming::default(),
        )
        .await
        .map(drop)
        .map_err(|_| LinkedPeerError::RpcFailed)
    }
}

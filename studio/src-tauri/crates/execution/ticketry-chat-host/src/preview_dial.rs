//! Open a T3 Preview tunnel and submit the peer's one-shot RPC proof.

use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use futures_util::SinkExt;
use reqwest::Url;
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{Error as WebSocketError, Message};
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream, client_async_tls_with_config};

use crate::linked_peer::LinkedPeerError;
use crate::secret::WsTicket;

const PROOF_FRAME_LIMIT: usize = 8192;
const DIAL_TIMEOUT: Duration = Duration::from_secs(10);

/// One fresh pair of credentials for the Preview dialler.
pub struct LinkedPeerTunnelTickets {
    origin: String,
    environment_id: String,
    rpc: WsTicket,
    media: WsTicket,
    /// Where T3 Code itself listens (plan D19): never a Preview port.
    t3_code_ports: RangeInclusive<u16>,
}

impl fmt::Debug for LinkedPeerTunnelTickets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinkedPeerTunnelTickets")
            .finish_non_exhaustive()
    }
}

impl LinkedPeerTunnelTickets {
    pub(crate) fn new(
        origin: String,
        environment_id: String,
        rpc: WsTicket,
        media: WsTicket,
        t3_code_ports: RangeInclusive<u16>,
    ) -> Self {
        Self {
            origin,
            environment_id,
            rpc,
            media,
            t3_code_ports,
        }
    }

    /// Which previously verified linked environment issued these tickets.
    pub fn environment_id(&self) -> &str {
        &self.environment_id
    }

    /// Opens one Preview WebSocket and sends the RPC ticket as its first
    /// binary message. The caller owns the socket and subsequent handshake.
    pub async fn open(
        self,
        port: u16,
    ) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>, LinkedPeerError> {
        if port < 1024 || self.t3_code_ports.contains(&port) {
            return Err(LinkedPeerError::TunnelPortRefused);
        }
        let frame = proof_frame(self.rpc.expose_for_header())?;
        let url = preview_url(&self.origin, port, self.media.expose_for_header())?;
        tokio::time::timeout(DIAL_TIMEOUT, async {
            let host = url
                .host_str()
                .ok_or(LinkedPeerError::TunnelFailed)?
                .trim_start_matches('[')
                .trim_end_matches(']');
            let authority_port = url
                .port_or_known_default()
                .ok_or(LinkedPeerError::TunnelFailed)?;
            let stream = TcpStream::connect((host, authority_port))
                .await
                .map_err(|_| LinkedPeerError::TunnelFailed)?;
            let connector = if url.scheme() == "wss" {
                Some(Connector::Rustls(Arc::new(tls_config()?)))
            } else {
                None
            };

            // The single handshake uses exactly this stream and request, so
            // a redirect cannot carry the media ticket to a different origin.
            let (mut socket, _) =
                client_async_tls_with_config(url.as_str(), stream, None, connector)
                    .await
                    .map_err(preview_upgrade_error)?;
            socket
                .send(frame)
                .await
                .map_err(|_| LinkedPeerError::TunnelFailed)?;
            Ok(socket)
        })
        .await
        .map_err(|_| LinkedPeerError::TunnelTimedOut)?
    }
}

fn preview_upgrade_error(error: WebSocketError) -> LinkedPeerError {
    if let WebSocketError::Http(response) = error {
        let marked = |key| {
            response
                .headers()
                .get(key)
                .is_some_and(|value| value.as_bytes() == b"1")
        };
        if marked("x-t3-tunnel-disabled") {
            return LinkedPeerError::PreviewDisabled;
        }
        if marked("x-t3-tunnel-port-refused") {
            return LinkedPeerError::NoBoardListener;
        }
    }
    LinkedPeerError::TunnelFailed
}

fn preview_url(origin: &str, port: u16, media: &str) -> Result<Url, LinkedPeerError> {
    let mut url = Url::parse(origin).map_err(|_| LinkedPeerError::TunnelFailed)?;
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme)
        .map_err(|()| LinkedPeerError::TunnelFailed)?;
    url.set_path("/api/preview/tunnel");
    url.query_pairs_mut()
        .append_pair("port", &port.to_string())
        .append_pair("wsTicket", media);
    Ok(url)
}

fn proof_frame(ticket: &str) -> Result<Message, LinkedPeerError> {
    if ticket.is_empty()
        || ticket.len() >= PROOF_FRAME_LIMIT
        || !ticket
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'~' | b'-'))
    {
        return Err(LinkedPeerError::TicketFailed);
    }
    let mut frame = Vec::with_capacity(ticket.len() + 1);
    frame.extend_from_slice(ticket.as_bytes());
    frame.push(b'\n');
    Ok(Message::Binary(frame.into()))
}

fn tls_config() -> Result<rustls::ClientConfig, LinkedPeerError> {
    // Use the same platform certificate verifier and provider as reqwest.
    rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .and_then(|builder| builder.with_platform_verifier())
    .map(|builder| builder.with_no_client_auth())
    .map_err(|_| LinkedPeerError::TunnelFailed)
}

#[cfg(test)]
#[path = "preview_dial_tests.rs"]
mod tests;

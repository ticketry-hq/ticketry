//! The one-shot WebSocket ticket the protocol requires, and the connect URL
//! that carries it.
//!
//! `POST /api/auth/websocket-ticket` with the bearer answers
//! `{ticket, expiresAt}` (five minutes). A ticket is minted for every connect
//! and never cached. [`WsUrl`]'s `Display` and `Debug` name only scheme, host,
//! port and path; the query, which carries the ticket, is never formatted.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;

use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::{BearerToken, WsTicket};

const TICKET_PATH: &str = "/api/auth/websocket-ticket";
const TICKET_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TicketError {
    Transport,
    AuthExpired,
    Rejected { status: u16 },
    Unreadable,
}

impl fmt::Display for TicketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport => f.write_str("the chat host did not answer the ticket request"),
            Self::AuthExpired => f.write_str("the chat host refused the session"),
            Self::Rejected { status } => write!(f, "the ticket request was refused ({status})"),
            Self::Unreadable => f.write_str("the ticket answer was unreadable"),
        }
    }
}

#[derive(Deserialize)]
struct TicketAnswer {
    ticket: WsTicket,
}

pub(crate) async fn mint_ws_ticket(
    origin: &str,
    bearer: &BearerToken,
) -> Result<WsTicket, TicketError> {
    let client = reqwest::Client::builder()
        .timeout(TICKET_TIMEOUT)
        .build()
        .map_err(|_| TicketError::Transport)?;
    request_ticket(&client, origin, bearer, TICKET_PATH).await
}

pub(crate) enum TicketPurpose {
    Rpc,
    Media,
}

pub(crate) async fn mint_ticket_on_origin(
    origin: &str,
    bearer: &BearerToken,
    purpose: TicketPurpose,
) -> Result<WsTicket, TicketError> {
    let client = reqwest::Client::builder()
        .timeout(TICKET_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| TicketError::Transport)?;
    match purpose {
        TicketPurpose::Media => {
            request_ticket(&client, origin, bearer, "/api/auth/websocket-ticket/media").await
        }
        TicketPurpose::Rpc => {
            match request_ticket(&client, origin, bearer, "/api/auth/websocket-ticket/rpc").await {
                Err(TicketError::Rejected { status: 404 | 405 }) => {
                    request_ticket(&client, origin, bearer, TICKET_PATH).await
                }
                result => result,
            }
        }
    }
}

async fn request_ticket(
    client: &reqwest::Client,
    origin: &str,
    bearer: &BearerToken,
    path: &str,
) -> Result<WsTicket, TicketError> {
    let response = client
        .post(format!("{origin}{path}"))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
        .map_err(|_| TicketError::Transport)?;
    match response.status().as_u16() {
        200 => {}
        401 => return Err(TicketError::AuthExpired),
        status => return Err(TicketError::Rejected { status }),
    }
    let body = response.bytes().await.map_err(|_| TicketError::Transport)?;
    let answer: TicketAnswer =
        serde_json::from_slice(&body).map_err(|_| TicketError::Unreadable)?;
    if answer.ticket.is_empty() {
        return Err(TicketError::Unreadable);
    }
    Ok(answer.ticket)
}

/// `ws://<host>:<port>/ws?orchestrationProtocol=2&wsTicket=<ticket>`.
pub(crate) struct WsUrl {
    base: String,
    ticket: WsTicket,
}

impl WsUrl {
    /// `origin` is `http://host:port`; the result keeps host and port.
    pub(crate) fn new(origin: &str, ticket: WsTicket) -> Self {
        let authority = origin
            .strip_prefix("http://")
            .unwrap_or(origin)
            .trim_end_matches('/');
        Self {
            base: format!("ws://{authority}/ws"),
            ticket,
        }
    }

    /// The full URL, for the connect call only.
    pub(crate) fn expose_for_connect(&self) -> String {
        format!(
            "{}?orchestrationProtocol={}&wsTicket={}",
            self.base,
            T3_PIN.protocol,
            percent_encode(self.ticket.expose_for_header())
        )
    }
}

impl fmt::Display for WsUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.base)
    }
}

impl fmt::Debug for WsUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WsUrl({})", self.base)
    }
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeServer;

    #[tokio::test]
    async fn a_ticket_is_minted_with_the_bearer() {
        let server = FakeServer::start().await;
        let ticket = mint_ws_ticket(&server.origin(), &BearerToken::new("tok-1".into()))
            .await
            .unwrap();
        assert_eq!(ticket.expose_for_header(), "tk-tok-1");
    }

    #[tokio::test]
    async fn an_unknown_bearer_is_auth_expired() {
        let server = FakeServer::start().await;
        let error = mint_ws_ticket(&server.origin(), &BearerToken::new("tok-expired".into()))
            .await
            .unwrap_err();
        assert_eq!(error, TicketError::AuthExpired);
    }

    #[test]
    fn the_url_display_omits_the_ticket() {
        let url = WsUrl::new("http://127.0.0.1:47831", WsTicket::new("s3cret+/".into()));
        assert_eq!(url.to_string(), "ws://127.0.0.1:47831/ws");
        assert!(!format!("{url:?}").contains("s3cret"));
        assert_eq!(
            url.expose_for_connect(),
            "ws://127.0.0.1:47831/ws?orchestrationProtocol=2&wsTicket=s3cret%2B%2F"
        );
    }
}

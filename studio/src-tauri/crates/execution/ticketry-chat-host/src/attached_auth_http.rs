//! The HTTP calls of signing in to the user's own T3 Code server, with no
//! policy: read the descriptor, exchange a one-time code, mint a chat-view
//! token, read the session. Answer shapes are the spike's
//! (`spike-results.md`, "Auth answers").
//!
//! No error here carries a response body: a body can echo a credential.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;

use crate::pairing::PairingToken;
use crate::pin::{EnvironmentDescriptor, PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;

const DESCRIPTOR_PATH: &str = "/.well-known/t3/environment";
const EXCHANGE_PATH: &str = "/oauth/token";
const PAIRING_TOKEN_PATH: &str = "/api/auth/pairing-token";
const SESSION_PATH: &str = "/api/auth/session";
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);

const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
const SUBJECT_TOKEN_TYPE: &str = "urn:t3:params:oauth:token-type:environment-bootstrap";
const REQUESTED_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:access_token";
const CLIENT_LABEL: &str = "Ticketry";

fn client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(AUTH_TIMEOUT)
        .build()
        .ok()
}

fn client_on_origin() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(AUTH_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()
}

/// What answered at the descriptor path.
#[derive(Debug)]
pub(crate) enum DescriptorRead {
    Answered(EnvironmentDescriptor),
    /// Something answered, but not with a T3 descriptor.
    NotT3,
    /// Nothing answered.
    NotAnswering,
}

/// Reads the descriptor with no credential.
pub(crate) async fn read_descriptor(origin: &str) -> DescriptorRead {
    let Some(client) = client() else {
        return DescriptorRead::NotAnswering;
    };
    descriptor_at(client, origin).await
}

pub(crate) async fn read_descriptor_on_origin(origin: &str) -> DescriptorRead {
    let Some(client) = client_on_origin() else {
        return DescriptorRead::NotAnswering;
    };
    descriptor_at(client, origin).await
}

pub(crate) async fn read_loopback_descriptor(port: u16) -> DescriptorRead {
    let Ok(client) = loopback_client(AUTH_TIMEOUT) else {
        return DescriptorRead::NotAnswering;
    };
    descriptor_at(client, &format!("http://127.0.0.1:{port}")).await
}

pub(crate) fn loopback_client(timeout: Duration) -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
}

async fn descriptor_at(client: reqwest::Client, origin: &str) -> DescriptorRead {
    let Ok(response) = client
        .get(format!("{origin}{DESCRIPTOR_PATH}"))
        .send()
        .await
    else {
        return DescriptorRead::NotAnswering;
    };
    // A T3 still starting answers 503: not answering yet, not another server.
    if response.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        return DescriptorRead::NotAnswering;
    }
    if !response.status().is_success() {
        return DescriptorRead::NotT3;
    }
    match response.bytes().await {
        Ok(body) => serde_json::from_slice(&body)
            .map(DescriptorRead::Answered)
            .unwrap_or(DescriptorRead::NotT3),
        Err(_) => DescriptorRead::NotAnswering,
    }
}

/// A call that did not give what was asked. Never carries a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthCallError {
    /// Nothing answered, or the answer stopped part way.
    Transport,
    /// 401: the code or bearer was not accepted.
    Unauthorized,
    /// Any other status.
    Refused { status: u16 },
    /// A success whose body was not the expected shape.
    Unreadable,
}

impl fmt::Display for AuthCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport => f.write_str("T3 Code did not answer"),
            Self::Unauthorized => f.write_str("T3 Code did not accept the sign-in"),
            Self::Refused { status } => write!(f, "T3 Code refused the request ({status})"),
            Self::Unreadable => f.write_str("T3 Code's answer was unreadable"),
        }
    }
}

pub(crate) async fn read_json<T: for<'de> Deserialize<'de>>(
    sent: Result<reqwest::Response, reqwest::Error>,
) -> Result<T, AuthCallError> {
    let response = sent.map_err(|_| AuthCallError::Transport)?;
    match response.status().as_u16() {
        200..=299 => {}
        401 => return Err(AuthCallError::Unauthorized),
        status => return Err(AuthCallError::Refused { status }),
    }
    let body = response
        .bytes()
        .await
        .map_err(|_| AuthCallError::Transport)?;
    serde_json::from_slice(&body).map_err(|_| AuthCallError::Unreadable)
}

/// The exchange's answer: a root bearer, its scopes and lifetime.
pub(crate) struct Exchanged {
    pub(crate) bearer: BearerToken,
    pub(crate) scopes: Vec<String>,
    pub(crate) expires_in_seconds: u64,
}

impl fmt::Debug for Exchanged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Exchanged")
            .field("scopes", &self.scopes)
            .field("expires_in_seconds", &self.expires_in_seconds)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct ExchangeAnswer {
    access_token: BearerToken,
    #[serde(default)]
    token_type: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    expires_in: u64,
}

/// `pairs` as an `application/x-www-form-urlencoded` body.
fn form_body(pairs: &[(&str, &str)]) -> String {
    let mut url = reqwest::Url::parse("form:").expect("a static URL parses");
    url.query_pairs_mut().extend_pairs(pairs);
    url.query().unwrap_or_default().to_owned()
}

/// `POST /oauth/token`: spends the one-time `code` for a root bearer.
pub(crate) async fn exchange_code(origin: &str, code: &str) -> Result<Exchanged, AuthCallError> {
    let client = client().ok_or(AuthCallError::Transport)?;
    exchange(client, origin, code, None).await
}

pub(crate) async fn exchange_linked_peer(
    origin: &str,
    credential: &BearerToken,
    scopes: &[&str],
) -> Result<BearerToken, AuthCallError> {
    let client = client_on_origin().ok_or(AuthCallError::Transport)?;
    let scope = scopes.join(" ");
    let answer = exchange(client, origin, credential.expose_for_header(), Some(&scope)).await?;
    if !scopes
        .iter()
        .all(|requested| answer.scopes.iter().any(|granted| granted == requested))
    {
        return Err(AuthCallError::Unreadable);
    }
    Ok(answer.bearer)
}

async fn exchange(
    client: reqwest::Client,
    origin: &str,
    code: &str,
    scope: Option<&str>,
) -> Result<Exchanged, AuthCallError> {
    let mut fields = vec![
        ("grant_type", GRANT_TYPE),
        ("subject_token", code),
        ("subject_token_type", SUBJECT_TOKEN_TYPE),
        ("requested_token_type", REQUESTED_TOKEN_TYPE),
        ("client_label", CLIENT_LABEL),
    ];
    if let Some(scope) = scope {
        fields.push(("scope", scope));
    }
    let request = client
        .post(format!("{origin}{EXCHANGE_PATH}"))
        .header("content-type", "application/x-www-form-urlencoded");
    let request = if scope.is_some() {
        request.header(PROTOCOL_HEADER, T3_PIN.protocol_text())
    } else {
        request
    };
    let answer: ExchangeAnswer = read_json(request.body(form_body(&fields)).send().await).await?;
    if answer.access_token.is_empty() || (scope.is_some() && answer.token_type != "Bearer") {
        return Err(AuthCallError::Unreadable);
    }
    Ok(Exchanged {
        bearer: answer.access_token,
        scopes: answer.scope.split_whitespace().map(str::to_owned).collect(),
        expires_in_seconds: answer.expires_in,
    })
}

#[derive(Deserialize)]
struct PairingTokenAnswer {
    credential: String,
}

/// `POST /api/auth/pairing-token`: a one-time chat-view token with `scopes`,
/// at the server's default lifetime (D-81).
pub(crate) async fn mint_pairing_token(
    origin: &str,
    bearer: &BearerToken,
    label: &str,
    scopes: &[&str],
) -> Result<PairingToken, AuthCallError> {
    let client = client().ok_or(AuthCallError::Transport)?;
    mint_pairing_token_with(client, origin, bearer, label, scopes).await
}

pub(crate) async fn mint_bound_pairing_token(
    origin: &str,
    bearer: &BearerToken,
    label: &str,
    scopes: &[&str],
) -> Result<PairingToken, AuthCallError> {
    let client = client_on_origin().ok_or(AuthCallError::Transport)?;
    mint_pairing_token_with(client, origin, bearer, label, scopes).await
}

async fn mint_pairing_token_with(
    client: reqwest::Client,
    origin: &str,
    bearer: &BearerToken,
    label: &str,
    scopes: &[&str],
) -> Result<PairingToken, AuthCallError> {
    let sent = client
        .post(format!("{origin}{PAIRING_TOKEN_PATH}"))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .json(&serde_json::json!({ "label": label, "scopes": scopes }))
        .send()
        .await;
    let answer: PairingTokenAnswer = read_json(sent).await?;
    if answer.credential.is_empty() {
        return Err(AuthCallError::Unreadable);
    }
    Ok(PairingToken::from_credential(answer.credential))
}

/// Whether the server still accepts the bearer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionRead {
    Authenticated,
    /// `{authenticated:false}` or a 401: the sign-in is no longer accepted.
    NotAuthenticated,
    /// Nothing answered, or an answer that says neither.
    Unreachable,
}

#[derive(Deserialize)]
struct SessionAnswer {
    #[serde(default)]
    authenticated: bool,
}

#[derive(Deserialize)]
struct SessionGrantsAnswer {
    #[serde(flatten)]
    session: SessionAnswer,
    permissions: Option<Vec<String>>,
    scopes: Option<Vec<String>>,
}

pub(crate) struct SessionGrants {
    pub(crate) has_access_write: Option<bool>,
    pub(crate) has_terminal_operate: Option<bool>,
}

/// The current grant, using the legacy scopes only if permissions are absent.
pub(crate) async fn read_session_grants_on_origin(
    origin: &str,
    bearer: &BearerToken,
) -> Result<SessionGrants, AuthCallError> {
    let client = client_on_origin().ok_or(AuthCallError::Transport)?;
    let answer: SessionGrantsAnswer = read_json(
        client
            .get(format!("{origin}{SESSION_PATH}"))
            .bearer_auth(bearer.expose_for_header())
            .send()
            .await,
    )
    .await?;
    if !answer.session.authenticated {
        return Err(AuthCallError::Unauthorized);
    }
    let grants = answer.permissions.or(answer.scopes);
    let has_grant = |name| {
        grants
            .as_ref()
            .map(|grants| grants.iter().any(|grant| grant == name))
    };
    Ok(SessionGrants {
        has_access_write: has_grant("access:write"),
        has_terminal_operate: has_grant("terminal:operate"),
    })
}

/// `GET /api/auth/session` with the bearer (the cheapest authenticated read).
pub(crate) async fn read_session(origin: &str, bearer: &BearerToken) -> SessionRead {
    let Some(client) = client() else {
        return SessionRead::Unreachable;
    };
    let sent = client
        .get(format!("{origin}{SESSION_PATH}"))
        .bearer_auth(bearer.expose_for_header())
        .send()
        .await;
    match read_json::<SessionAnswer>(sent).await {
        Ok(SessionAnswer {
            authenticated: true,
        }) => SessionRead::Authenticated,
        Ok(_) | Err(AuthCallError::Unauthorized) => SessionRead::NotAuthenticated,
        Err(_) => SessionRead::Unreachable,
    }
}

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Form, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use tokio::task::JoinHandle;

use super::*;
use crate::attached_host::AttachedHostConfig;
use crate::attached_sign_in::connect;
use crate::host_status::ChatHostStatus;
use crate::linked_peer_readiness::LinkedPeerReadiness;
use crate::pin::PROTOCOL_HEADER;
use crate::test_support::FakeServer;

const PAIRING: &str = "a-one-shot-pairing";
const BEARER: &str = "a-preview-bearer";
const RPC: &str = "a-rpc-ticket";
const MEDIA: &str = "a-media-ticket";
/// Stands in for T3 Code's own port, which tests never name (plan D19).
const T3_CODE_PORTS: RangeInclusive<u16> = 41_000..=41_000;

struct DestinationState {
    environment_id: &'static str,
    exchange_redirect: Option<String>,
    media_redirect: Mutex<Option<String>>,
    exchange_scope: Mutex<&'static str>,
    same_tickets: bool,
    calls: Mutex<Vec<&'static str>>,
}

struct Destination {
    origin: String,
    state: Arc<DestinationState>,
    task: JoinHandle<()>,
}

impl Destination {
    async fn start(
        environment_id: &'static str,
        exchange_redirect: Option<String>,
        same_tickets: bool,
    ) -> Self {
        let state = Arc::new(DestinationState {
            environment_id,
            exchange_redirect,
            media_redirect: Mutex::default(),
            exchange_scope: Mutex::new("orchestration:read terminal:operate"),
            same_tickets,
            calls: Mutex::default(),
        });
        let router = Router::new()
            .route("/.well-known/t3/environment", get(descriptor))
            .route("/oauth/token", post(exchange))
            .route("/api/auth/websocket-ticket/rpc", post(rpc_ticket))
            .route("/api/auth/websocket-ticket/media", post(media_ticket))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            origin,
            state,
            task,
        }
    }

    fn calls(&self) -> Vec<&'static str> {
        self.state.calls.lock().unwrap().clone()
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn descriptor(
    State(state): State<Arc<DestinationState>>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    assert!(!headers.contains_key("authorization"));
    state.calls.lock().unwrap().push("descriptor");
    Json(json!({"environmentId": state.environment_id,
                "orchestrationProtocolVersion": T3_PIN.protocol, "serverVersion": "0.1.15"}))
}

async fn exchange(
    State(state): State<Arc<DestinationState>>,
    headers: HeaderMap,
    Form(body): Form<HashMap<String, String>>,
) -> Response {
    assert!(!headers.contains_key("authorization"));
    assert_eq!(headers[PROTOCOL_HEADER], T3_PIN.protocol_text());
    assert_eq!(
        body["grant_type"],
        "urn:ietf:params:oauth:grant-type:token-exchange"
    );
    assert_eq!(
        body["subject_token_type"],
        "urn:t3:params:oauth:token-type:environment-bootstrap"
    );
    assert_eq!(
        body["requested_token_type"],
        "urn:ietf:params:oauth:token-type:access_token"
    );
    assert_eq!(body["subject_token"], PAIRING);
    assert_eq!(body["scope"], "terminal:operate");
    state.calls.lock().unwrap().push("exchange");
    if let Some(redirect) = &state.exchange_redirect {
        return Redirect::temporary(redirect).into_response();
    }
    Json(json!({
        "access_token": BEARER,
        "token_type": "Bearer",
        "scope": *state.exchange_scope.lock().unwrap()
    }))
    .into_response()
}

async fn rpc_ticket(
    State(state): State<Arc<DestinationState>>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    assert_eq!(headers["authorization"], format!("Bearer {BEARER}"));
    assert_eq!(headers[PROTOCOL_HEADER], T3_PIN.protocol_text());
    state.calls.lock().unwrap().push("rpc ticket");
    Json(json!({ "ticket": RPC }))
}

async fn media_ticket(State(state): State<Arc<DestinationState>>, headers: HeaderMap) -> Response {
    assert_eq!(headers["authorization"], format!("Bearer {BEARER}"));
    state.calls.lock().unwrap().push("media ticket");
    if let Some(redirect) = state.media_redirect.lock().unwrap().as_deref() {
        return Redirect::temporary(redirect).into_response();
    }
    Json(json!({ "ticket": if state.same_tickets { RPC } else { MEDIA } })).into_response()
}

fn pair_reply(urls: &[&str]) -> serde_json::Value {
    json!({
        "type": "credential",
        "environmentId": "remote",
        "urls": urls,
        "credential": PAIRING
    })
}

#[tokio::test]
async fn attached_host_pairs_and_uses_separate_preview_credentials() {
    let destination = Destination::start("remote", None, false).await;
    let other = Destination::start("someone-else", None, false).await;
    let source = FakeServer::start().await;
    source.state.peer_replies.lock().unwrap().extend([
        (
            "peerLinks.list",
            json!({"links": [{
                "environmentId": "remote", "label": "Other Mac",
                "access": "full-access", "status": "reachable"
            }]}),
        ),
        (
            "peerLinks.pairClient",
            pair_reply(&[&source.origin(), &other.origin, &destination.origin]),
        ),
    ]);
    let (_data, host) = attach_source(&source).await;

    assert_eq!(
        host.linked_peers().await.unwrap(),
        vec![LinkedPeer {
            environment_id: "remote".to_owned(),
            label: "Other Mac".to_owned(),
            access: "full-access".to_owned(),
            status: "reachable".to_owned(),
        }]
    );
    let session = host.pair_linked_peer("remote").await.unwrap();
    assert_eq!(
        source.requests(),
        vec![
            ("peerLinks.list".to_owned(), json!({})),
            (
                "peerLinks.pairClient".to_owned(),
                json!({ "environmentId": "remote" })
            ),
        ]
    );
    assert!(!format!("{session:?}").contains(BEARER));
    assert_eq!(other.calls(), ["descriptor"]);
    assert_eq!(destination.calls(), ["descriptor", "exchange"]);

    let tickets = session.mint_tunnel_tickets().await.unwrap();
    assert!(!format!("{tickets:?}").contains(RPC));
    assert!(!format!("{tickets:?}").contains(MEDIA));
    assert_eq!(
        destination.calls(),
        [
            "descriptor",
            "exchange",
            "descriptor",
            "rpc ticket",
            "media ticket"
        ]
    );
    // The host's own T3 Code ports are refused before anything is dialled.
    assert_eq!(
        tickets.open(*T3_CODE_PORTS.start()).await.unwrap_err(),
        LinkedPeerError::TunnelPortRefused
    );
    host.shutdown().await;
}

async fn attach_source(source: &FakeServer) -> (tempfile::TempDir, Arc<AttachedHost>) {
    source.state.auth.set_environment_id("local");
    let code = "SGJL4Y8K23XM";
    source.state.auth.add_code(code);
    let data = tempfile::tempdir().unwrap();
    connect(
        &format!("{}/pair#token={code}", source.origin()),
        |_| async { Ok(()) },
    )
    .await
    .unwrap()
    .save(data.path())
    .unwrap();
    let host = AttachedHost::start(AttachedHostConfig::new(data.path().to_owned(), None, T3_CODE_PORTS));
    let mut status = host.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|s| *s == ChatHostStatus::Ready),
    )
    .await
    .unwrap()
    .unwrap();
    (data, host)
}

#[tokio::test]
async fn readiness_reads_current_settings_and_permissions_without_pairing() {
    let source = FakeServer::start().await;
    let (_data, host) = attach_source(&source).await;
    let cases = [
        (
            json!({"linkedEnvironmentsEnabled": true, "enablePreviewTunnel": true}),
            json!({"authenticated": true, "permissions": ["access:write"], "scopes": []}),
            Some(true),
            Some(true),
            Some(false),
            Some(true),
        ),
        (
            json!({"linkedEnvironmentsEnabled": false, "enablePreviewTunnel": false}),
            json!({"authenticated": true, "permissions": ["terminal:operate"], "scopes": ["access:write"]}),
            Some(false),
            Some(false),
            Some(true),
            Some(false),
        ),
        (
            json!({}),
            json!({"authenticated": true, "scopes": ["access:write", "terminal:operate"]}),
            None,
            Some(true),
            Some(true),
            None,
        ),
        (json!({}), json!({"authenticated": true}), None, None, None, None),
    ];
    for (settings, session, enabled, has_access_write, has_terminal_operate, preview_tunnel) in
        cases
    {
        source
            .state
            .peer_replies
            .lock()
            .unwrap()
            .insert("server.getSettings", settings);
        source.state.auth.set_session_answer(session);
        assert_eq!(
            host.linked_peer_readiness().await.unwrap(),
            LinkedPeerReadiness {
                linked_environments_enabled: enabled,
                session_has_access_write: has_access_write,
                session_has_terminal_operate: has_terminal_operate,
                preview_tunnel_enabled: preview_tunnel,
            },
        );
    }
    assert_eq!(
        source.requests(),
        vec![("server.getSettings".to_owned(), json!({})); 4]
    );
    host.shutdown().await;
}

#[tokio::test]
async fn the_verified_origin_cannot_redirect_the_one_shot_exchange() {
    let target = Destination::start("remote", None, false).await;
    let redirect = Destination::start(
        "remote",
        Some(format!("{}/oauth/token", target.origin)),
        false,
    )
    .await;
    let reply = pair_reply(&[&redirect.origin, &target.origin]);

    assert_eq!(
        redeem_peer_reply(reply, "", "remote", &[PREVIEW_SCOPE], &T3_CODE_PORTS)
            .await
            .unwrap_err(),
        LinkedPeerError::ExchangeFailed
    );
    assert_eq!(redirect.calls(), ["descriptor", "exchange"]);
    assert!(target.calls().is_empty());
}

#[tokio::test]
async fn a_remote_server_must_provide_distinct_tickets() {
    let target = Destination::start("remote", None, true).await;
    let session = redeem_peer_reply(
        pair_reply(&[&target.origin]),
        "",
        "remote",
        &[PREVIEW_SCOPE],
        &T3_CODE_PORTS,
    )
    .await
    .unwrap();
    assert_eq!(
        session.mint_tunnel_tickets().await.unwrap_err(),
        LinkedPeerError::TicketFailed
    );
}

#[tokio::test]
async fn a_pair_reply_for_another_environment_is_refused_before_any_exchange() {
    let target = Destination::start("remote", None, false).await;
    for named in ["someone-else", ""] {
        let reply = json!({
            "type": "credential",
            "environmentId": named,
            "urls": [&target.origin],
            "credential": PAIRING
        });
        assert_eq!(
            redeem_peer_reply(reply, "", "remote", &[PREVIEW_SCOPE], &T3_CODE_PORTS)
                .await
                .unwrap_err(),
            LinkedPeerError::EnvironmentMismatch
        );
    }
    // Not even the credential-free descriptor read: the reply alone is refused.
    assert!(target.calls().is_empty());
}

#[tokio::test]
async fn neither_missing_permission_nor_a_redirected_ticket_qualifies() {
    let target = Destination::start("remote", None, false).await;
    let outside = Destination::start("remote", None, false).await;
    let reply = pair_reply(&[&target.origin]);
    *target.state.exchange_scope.lock().unwrap() = "orchestration:read";
    assert_eq!(
        redeem_peer_reply(reply.clone(), "", "remote", &[PREVIEW_SCOPE], &T3_CODE_PORTS)
            .await
            .unwrap_err(),
        LinkedPeerError::ExchangeFailed,
    );

    *target.state.exchange_scope.lock().unwrap() = "terminal:operate";
    *target.state.media_redirect.lock().unwrap() = Some(format!(
        "{}/api/auth/websocket-ticket/media",
        outside.origin
    ));
    let session = redeem_peer_reply(reply, "", "remote", &[PREVIEW_SCOPE], &T3_CODE_PORTS)
        .await
        .unwrap();
    assert_eq!(
        session.mint_tunnel_tickets().await.unwrap_err(),
        LinkedPeerError::TicketFailed,
    );
    assert!(outside.calls().is_empty());
}

#[test]
fn requires_https_except_for_literal_loopback() {
    for origin in [
        "https://example.invalid",
        "https://192.0.2.1:7780",
        "http://127.0.0.1:7780",
        "http://[::1]:7780",
    ] {
        assert_eq!(secure_peer_origin(origin).as_deref(), Some(origin));
    }
    for discarded in [
        "http://example.invalid",
        "http://192.0.2.1:7780",
        "http://[2001:db8::1]:7780",
        "http://localhost:7780",
        "https://user:pass@example.invalid",
        "https://example.invalid/not-an-origin",
    ] {
        assert_eq!(secure_peer_origin(discarded), None);
    }
}

//! A remote chat against two fake T3 Code servers: this Mac's own (the
//! source, which answers `peerLinks.*`) and the other Mac's (the destination).
//! The view session is paired with the chat scopes plus `access:write`, and
//! every later credentialed call re-verifies the destination's identity first.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use super::*;
use crate::attached_host::AttachedHostConfig;
use crate::attached_sign_in::connect;
use crate::host_status::ChatHostStatus;
use crate::pairing::mint_pairing_token;
use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::test_support::FakeServer;

const PAIRING: &str = "a-one-shot-view-pairing";
const BEARER: &str = "a-linked-view-bearer";
const VIEW_TOKEN: &str = "a-chat-view-token";
const THREAD: &str = "thread-on-the-other-mac";

struct ChatDestinationState {
    environment_id: Mutex<&'static str>,
    protocol: Mutex<u32>,
    /// Each request's path and whether it carried an Authorization header.
    calls: Mutex<Vec<(String, bool)>>,
}

struct ChatDestination {
    origin: String,
    state: Arc<ChatDestinationState>,
    task: JoinHandle<()>,
}

impl ChatDestination {
    async fn start(environment_id: &'static str) -> Self {
        let state = Arc::new(ChatDestinationState {
            environment_id: Mutex::new(environment_id),
            protocol: Mutex::new(T3_PIN.protocol),
            calls: Mutex::default(),
        });
        let router = Router::new()
            .route("/.well-known/t3/environment", get(descriptor))
            .route("/oauth/token", post(exchange))
            .route("/api/auth/pairing-token", post(view_token))
            .route("/api/orchestration/threads/{id}", get(thread))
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

    fn calls(&self) -> Vec<(String, bool)> {
        self.state.calls.lock().unwrap().clone()
    }

    fn report_as(&self, environment_id: &'static str) {
        *self.state.environment_id.lock().unwrap() = environment_id;
    }

    fn report_protocol(&self, protocol: u32) {
        *self.state.protocol.lock().unwrap() = protocol;
    }
}

impl Drop for ChatDestination {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn record(state: &ChatDestinationState, path: &str, headers: &HeaderMap) {
    state
        .calls
        .lock()
        .unwrap()
        .push((path.to_owned(), headers.contains_key("authorization")));
}

async fn descriptor(
    State(state): State<Arc<ChatDestinationState>>,
    headers: HeaderMap,
) -> Json<Value> {
    record(&state, "descriptor", &headers);
    Json(json!({
        "environmentId": *state.environment_id.lock().unwrap(),
        "orchestrationProtocolVersion": *state.protocol.lock().unwrap(),
        "serverVersion": "0.1.15"
    }))
}

async fn exchange(
    State(state): State<Arc<ChatDestinationState>>,
    headers: HeaderMap,
    Form(body): Form<HashMap<String, String>>,
) -> Json<Value> {
    record(&state, "exchange", &headers);
    assert_eq!(headers[PROTOCOL_HEADER], T3_PIN.protocol_text());
    assert_eq!(body["subject_token"], PAIRING);
    // The view session is the chat scopes plus `access:write`, never Preview's.
    assert_eq!(
        body["scope"],
        "orchestration:read orchestration:operate access:write"
    );
    Json(json!({
        "access_token": BEARER,
        "token_type": "Bearer",
        "scope": body["scope"]
    }))
}

async fn view_token(
    State(state): State<Arc<ChatDestinationState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    record(&state, "pairing token", &headers);
    assert_eq!(headers["authorization"], format!("Bearer {BEARER}"));
    // The web view's own token carries only the chat scopes.
    assert_eq!(
        body["scopes"],
        json!(["orchestration:read", "orchestration:operate"])
    );
    Json(json!({ "credential": VIEW_TOKEN }))
}

async fn thread(State(state): State<Arc<ChatDestinationState>>, headers: HeaderMap) -> Response {
    record(&state, "thread", &headers);
    assert_eq!(headers["authorization"], format!("Bearer {BEARER}"));
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "reason": "thread_not_found" })),
    )
        .into_response()
}

fn source_replies(source: &FakeServer, destination: &str) {
    source.state.peer_replies.lock().unwrap().extend([
        (
            "peerLinks.list",
            json!({"links": [{
                "environmentId": "remote", "label": "Other Mac",
                "access": "full-access", "status": "reachable",
                "urls": [destination]
            }]}),
        ),
        (
            "peerLinks.pairClient",
            json!({
                "type": "credential", "environmentId": "remote",
                "urls": [source.origin(), destination], "credential": PAIRING
            }),
        ),
    ]);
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
    let host = AttachedHost::start(AttachedHostConfig::new(data.path().to_owned(), None, 1..=0));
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

fn call(path: &str, authorized: bool) -> (String, bool) {
    (path.to_owned(), authorized)
}

#[tokio::test]
async fn a_linked_chat_pairs_for_the_view_and_reverifies_the_destination_before_each_credential() {
    let destination = ChatDestination::start("remote").await;
    let source = FakeServer::start().await;
    source_replies(&source, &destination.origin);
    let (_data, host) = attach_source(&source).await;

    let endpoint = host
        .linked_board_chat_endpoint("remote", "board-run".into(), THREAD.into())
        .await
        .unwrap();
    assert_eq!(
        source.requests(),
        vec![(
            "peerLinks.pairClient".to_owned(),
            json!({ "environmentId": "remote" })
        )]
    );
    assert_eq!(endpoint.origin(), destination.origin);
    assert_eq!(endpoint.environment_id(), "remote");
    assert_eq!(endpoint.thread_path(THREAD), format!("/remote/{THREAD}"));
    assert!(!format!("{endpoint:?}").contains(BEARER));
    assert_eq!(
        destination.calls(),
        [call("descriptor", false), call("exchange", false)]
    );

    // The right identity: the token and the standing use the view bearer,
    // each after a fresh, credential-free descriptor read.
    let token = mint_pairing_token(endpoint.as_ref()).await.unwrap();
    assert_eq!(token.expose_for_url_fragment(), VIEW_TOKEN);
    assert_eq!(
        endpoint.thread_standing(THREAD).await,
        ThreadStanding::Missing
    );
    assert_eq!(
        destination.calls()[2..],
        [
            call("descriptor", false),
            call("pairing token", true),
            call("descriptor", false),
            call("thread", true),
        ]
    );

    // Another server now answers at that address: no credential goes to it.
    destination.report_as("someone-else");
    let before = destination.calls().len();
    assert!(mint_pairing_token(endpoint.as_ref()).await.is_err());
    assert_eq!(
        endpoint.thread_standing(THREAD).await,
        ThreadStanding::Unreachable
    );
    assert_eq!(
        destination.calls()[before..],
        [call("descriptor", false), call("descriptor", false)]
    );

    // An incompatible protocol on the right identity is refused the same way.
    destination.report_as("remote");
    destination.report_protocol(T3_PIN.protocol + 1);
    let before = destination.calls().len();
    assert!(mint_pairing_token(endpoint.as_ref()).await.is_err());
    assert_eq!(destination.calls()[before..], [call("descriptor", false)]);
    host.shutdown().await;
}

#[tokio::test]
async fn a_linked_chat_on_another_protocol_pairs_nothing_until_the_versions_match() {
    let destination = ChatDestination::start("remote").await;
    destination.report_protocol(T3_PIN.protocol + 1);
    let source = FakeServer::start().await;
    source_replies(&source, &destination.origin);
    let (_data, host) = attach_source(&source).await;
    let thread_url = format!("{}/remote/{THREAD}", destination.origin);

    assert_eq!(
        host.linked_board_chat_endpoint("remote", "board-run".into(), THREAD.into())
            .await
            .unwrap_err(),
        LinkedPeerError::IncompatibleProtocol
    );
    // The recovery check reads descriptors only.
    assert_eq!(
        host.linked_board_chat_preflight("remote", THREAD)
            .await
            .unwrap(),
        RemoteChatViewPreflight::VersionMismatch {
            thread_url: thread_url.clone()
        }
    );
    assert!(
        destination
            .calls()
            .iter()
            .all(|(path, authorized)| path == "descriptor" && !authorized)
    );

    destination.report_protocol(T3_PIN.protocol);
    assert_eq!(
        host.linked_board_chat_preflight("remote", THREAD)
            .await
            .unwrap(),
        RemoteChatViewPreflight::Compatible {
            origin: destination.origin.clone(),
            thread_url
        }
    );
    assert!(
        host.linked_board_chat_endpoint("remote", "board-run".into(), THREAD.into())
            .await
            .is_ok()
    );
    assert_eq!(
        destination
            .calls()
            .iter()
            .filter(|(path, _)| path == "exchange")
            .count(),
        1
    );
    host.shutdown().await;
}

#[tokio::test]
async fn an_unreachable_or_impersonated_owning_mac_gets_no_view_session() {
    let impostor = ChatDestination::start("someone-else").await;
    let source = FakeServer::start().await;
    source_replies(&source, &impostor.origin);
    let (_data, host) = attach_source(&source).await;
    assert_eq!(
        host.linked_board_chat_endpoint("remote", "board-run".into(), THREAD.into())
            .await
            .unwrap_err(),
        LinkedPeerError::EnvironmentMismatch
    );
    assert_eq!(impostor.calls(), [call("descriptor", false)]);

    // Nothing answers at the address T3 Code returned.
    let gone = impostor.origin.clone();
    drop(impostor);
    source_replies(&source, &gone);
    assert_eq!(
        host.linked_board_chat_endpoint("remote", "board-run".into(), THREAD.into())
            .await
            .unwrap_err(),
        LinkedPeerError::Unreachable
    );
    host.shutdown().await;
}

#[test]
fn treats_a_delegated_t3_id_as_one_opaque_segment() {
    assert_eq!(
        encode_chat_path("https://example.invalid", "office", "mcp:launch:%23one").unwrap(),
        "/office/mcp:launch:%2523one"
    );
}

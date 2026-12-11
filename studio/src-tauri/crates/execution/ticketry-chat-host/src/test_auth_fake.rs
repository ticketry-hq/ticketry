//! The sign-in routes of the test `FakeServer` (exchange, chat-view tokens,
//! session), split out of `test_support.rs`. Answer shapes follow the spike.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use serde_json::{json, Value};

use crate::test_support::FakeServerState;

/// The root bearer the fake issues. Starts with `tok-` so the fake's other
/// routes accept it too.
pub(crate) const ROOT_BEARER: &str = "tok-root-attached-sentinel";
/// Every scope a default T3 link carries that Ticketry reads.
pub(crate) const FULL_SCOPE: &str =
    "orchestration:read orchestration:operate settings:write providers:manage access:read access:write";

/// What the sign-in routes answer and what they were sent.
#[derive(Default)]
pub(crate) struct AuthFake {
    codes: Mutex<HashSet<String>>,
    scope: Mutex<Option<String>>,
    pub(crate) environment_id: Mutex<Option<String>>,
    pub(crate) protocol: Mutex<Option<u32>>,
    revoked: AtomicBool,
    minted: AtomicU32,
    paths: Mutex<Vec<String>>,
    pairing_requests: Mutex<Vec<Value>>,
    session_answer: Mutex<Option<Value>>,
}

impl AuthFake {
    /// Makes `code` a valid one-time code.
    pub(crate) fn add_code(&self, code: &str) {
        self.codes.lock().unwrap().insert(code.to_owned());
    }

    pub(crate) fn set_scope(&self, scope: &str) {
        *self.scope.lock().unwrap() = Some(scope.to_owned());
    }

    pub(crate) fn set_environment_id(&self, id: &str) {
        *self.environment_id.lock().unwrap() = Some(id.to_owned());
    }

    pub(crate) fn set_protocol(&self, protocol: u32) {
        *self.protocol.lock().unwrap() = Some(protocol);
    }

    pub(crate) fn set_session_answer(&self, answer: Value) {
        *self.session_answer.lock().unwrap() = Some(answer);
    }

    /// From now on the session read answers `{authenticated:false}`.
    pub(crate) fn revoke(&self) {
        self.revoked.store(true, Ordering::SeqCst);
    }

    /// Every sign-in path hit, in order.
    pub(crate) fn paths(&self) -> Vec<String> {
        self.paths.lock().unwrap().clone()
    }

    /// Every `/api/auth/pairing-token` body.
    pub(crate) fn pairing_requests(&self) -> Vec<Value> {
        self.pairing_requests.lock().unwrap().clone()
    }

    fn hit(&self, path: &str) {
        self.paths.lock().unwrap().push(path.to_owned());
    }
}

/// The routes, merged into `FakeServer`'s router.
pub(crate) fn routes() -> Router<Arc<FakeServerState>> {
    Router::new()
        .route("/oauth/token", post(exchange))
        .route("/api/auth/pairing-token", post(pairing_token))
        .route("/api/auth/session", get(session))
}

fn root_bearer(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == format!("Bearer {ROOT_BEARER}"))
}

fn auth_invalid() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(
            json!({"_tag": "EnvironmentAuthInvalidError", "code": "auth_invalid",
                    "reason": "invalid_credential"}),
        ),
    )
        .into_response()
}

async fn exchange(
    State(state): State<Arc<FakeServerState>>,
    Form(form): Form<Vec<(String, String)>>,
) -> Response {
    let auth = &state.auth;
    auth.hit("/oauth/token");
    let field = |name: &str| {
        form.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    if field("grant_type") != Some("urn:ietf:params:oauth:grant-type:token-exchange")
        || field("subject_token_type")
            != Some("urn:t3:params:oauth:token-type:environment-bootstrap")
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(code) = field("subject_token") else {
        return auth_invalid();
    };
    if !auth.codes.lock().unwrap().remove(code) {
        return auth_invalid();
    }
    let scope = auth
        .scope
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| FULL_SCOPE.to_owned());
    Json(json!({"access_token": ROOT_BEARER,
                "issued_token_type": "urn:ietf:params:oauth:token-type:access_token",
                "token_type": "Bearer", "expires_in": 2_592_000, "scope": scope}))
    .into_response()
}

async fn pairing_token(
    State(state): State<Arc<FakeServerState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let auth = &state.auth;
    auth.hit("/api/auth/pairing-token");
    if !root_bearer(&headers) || auth.revoked.load(Ordering::SeqCst) {
        return auth_invalid();
    }
    auth.pairing_requests.lock().unwrap().push(body.clone());
    let n = auth.minted.fetch_add(1, Ordering::SeqCst) + 1;
    Json(
        json!({"id": format!("pt-{n}"), "credential": format!("view-sentinel-{n}"),
                "label": body["label"], "expiresAt": "2026-12-09T02:05:00Z"}),
    )
    .into_response()
}

async fn session(State(state): State<Arc<FakeServerState>>, headers: HeaderMap) -> Response {
    let auth = &state.auth;
    auth.hit("/api/auth/session");
    if root_bearer(&headers) && !auth.revoked.load(Ordering::SeqCst) {
        let body = auth
            .session_answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| {
                json!({"authenticated": true, "scopes": ["orchestration:read"],
                   "sessionId": "s-1", "expiresAt": "2027-01-08T02:00:00Z"})
            });
        Json(body).into_response()
    } else {
        Json(json!({"authenticated": false})).into_response()
    }
}

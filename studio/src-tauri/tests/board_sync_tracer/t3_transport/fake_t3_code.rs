//! An in-process T3 Code server with the slice of the protocol a Board link
//! uses: sign-in, the descriptor, session reads, WebSocket tickets, the
//! linked-peer RPCs, client-pairing redemption and the Preview tunnel. Two of
//! them, linked to each other, stand in for the two Macs' T3 Code servers.

use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex, OnceLock,
    },
};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Form, Json, Router,
};
use serde_json::{json, Value};
use ticketry_chat_host::T3_PIN;
use tokio::{net::TcpListener, task::JoinHandle};

#[path = "fake_t3_peer_routes.rs"]
mod peer_routes;

/// The scopes a default T3 link grants its root sign-in.
const ROOT_SCOPE: &str =
    "orchestration:read orchestration:operate settings:write providers:manage access:read access:write";
/// The only scope a redeemed client pairing may ask for.
const PREVIEW_SCOPE: &str = "terminal:operate";
const CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

pub(super) struct FakeT3Code {
    state: Arc<FakeState>,
    task: JoinHandle<()>,
}

pub(super) struct FakeState {
    environment_id: String,
    origin: String,
    pairing_code: Mutex<Option<String>>,
    root_bearer: String,
    minted: AtomicU32,
    /// Client pairings issued by the linked server for redemption here.
    peer_codes: Mutex<HashSet<String>>,
    peer_bearers: Mutex<HashSet<String>>,
    rpc_tickets: Mutex<HashSet<String>>,
    media_tickets: Mutex<HashSet<String>>,
    tunnels: AtomicU32,
    preview_port: OnceLock<u16>,
    peer: OnceLock<Arc<FakeState>>,
}

impl FakeT3Code {
    pub(super) async fn start(environment_id: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fake T3");
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(FakeState {
            environment_id: environment_id.to_owned(),
            root_bearer: format!("root-{}", uuid::Uuid::new_v4().simple()),
            pairing_code: Mutex::new(Some(code(uuid::Uuid::new_v4()))),
            minted: AtomicU32::new(0),
            peer_codes: Mutex::default(),
            peer_bearers: Mutex::default(),
            rpc_tickets: Mutex::default(),
            media_tickets: Mutex::default(),
            tunnels: AtomicU32::new(0),
            preview_port: OnceLock::new(),
            peer: OnceLock::new(),
            origin,
        });
        let router = Router::new()
            .route("/.well-known/t3/environment", get(descriptor))
            .route("/oauth/token", post(exchange))
            .route("/api/auth/session", get(session))
            .route("/api/auth/websocket-ticket", post(rpc_ticket))
            .route("/api/auth/websocket-ticket/rpc", post(rpc_ticket))
            .route("/api/auth/websocket-ticket/media", post(media_ticket))
            .merge(peer_routes::routes())
            .with_state(state.clone());
        let task = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("serve fake T3");
        });
        Self { state, task }
    }

    /// Link both servers with Full access, as T3's Linked environments do.
    pub(super) fn link(&self, other: &Self) {
        assert!(self.state.peer.set(other.state.clone()).is_ok());
        assert!(other.state.peer.set(self.state.clone()).is_ok());
    }

    pub(super) fn port(&self) -> u16 {
        self.state
            .origin
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    }

    pub(super) fn environment_id(&self) -> &str {
        &self.state.environment_id
    }

    /// How many Preview tunnels this server has relayed to a listener.
    pub(super) fn tunnels(&self) -> u32 {
        self.state.tunnels.load(Ordering::SeqCst)
    }

    /// Keep Preview on this fake Mac's Board port when several Macs share loopback.
    #[allow(dead_code)]
    pub(super) fn restrict_preview_to(&self, port: u16) {
        self.state.preview_port.set(port).unwrap();
    }

    /// The one-time code of this server's pairing link for the root sign-in.
    pub(super) fn pairing_code(&self) -> String {
        self.state
            .pairing_code
            .lock()
            .unwrap()
            .clone()
            .expect("sign in once")
    }
}

impl Drop for FakeT3Code {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeState {
    fn mint(&self, prefix: &str) -> String {
        format!("{prefix}-{}", self.minted.fetch_add(1, Ordering::SeqCst))
    }

    fn origin_link(&self) -> String {
        format!("{}/", self.origin)
    }

    /// Answer a linked-peer RPC on this server's authenticated socket.
    fn peer_reply(&self, tag: &str, payload: &Value) -> Value {
        let Some(peer) = self.peer.get() else {
            return json!({ "links": [], "type": "unsupported", "reason": "unreachable" });
        };
        match tag {
            "peerLinks.list" => json!({ "links": [{
                "environmentId": peer.environment_id, "label": "Linked fake Mac",
                "access": "full", "status": "connected", "urls": [peer.origin_link()],
            }]}),
            "peerLinks.pairClient" if payload["environmentId"] == peer.environment_id.as_str() => {
                let credential = peer.mint("pair");
                peer.peer_codes.lock().unwrap().insert(credential.clone());
                json!({ "type": "credential", "environmentId": peer.environment_id,
                        "credential": credential, "urls": [peer.origin_link()] })
            }
            "peerLinks.pairClient" => json!({ "type": "unsupported", "reason": "unreachable" }),
            _ => Value::Null,
        }
    }

    /// Spend a one-shot RPC ticket minted by this server.
    fn redeem_rpc_ticket(&self, ticket: &str) -> bool {
        self.rpc_tickets.lock().unwrap().remove(ticket)
    }

    fn redeem_media_ticket(&self, ticket: &str) -> bool {
        self.media_tickets.lock().unwrap().remove(ticket)
    }
}

fn code(seed: uuid::Uuid) -> String {
    seed.as_bytes()[..12]
        .iter()
        .map(|byte| char::from(CODE_ALPHABET[usize::from(*byte) % CODE_ALPHABET.len()]))
        .collect()
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "code": "auth_invalid", "reason": "invalid_credential" })),
    )
        .into_response()
}

async fn descriptor(State(state): State<Arc<FakeState>>) -> Json<Value> {
    Json(json!({
        "environmentId": state.environment_id, "label": "Fake T3 Code",
        "serverVersion": T3_PIN.version,
        "orchestrationProtocolVersion": T3_PIN.protocol,
        "databaseMigration": T3_PIN.migration,
    }))
}

async fn exchange(
    State(state): State<Arc<FakeState>>,
    Form(form): Form<Vec<(String, String)>>,
) -> Response {
    let field = |name: &str| {
        form.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    if field("grant_type") != Some("urn:ietf:params:oauth:grant-type:token-exchange") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let subject = field("subject_token").unwrap_or_default();
    let (access_token, scope) = {
        let mut root_code = state.pairing_code.lock().unwrap();
        if root_code.as_deref() == Some(subject) && field("scope").is_none() {
            *root_code = None;
            (state.root_bearer.clone(), ROOT_SCOPE)
        } else if field("scope") == Some(PREVIEW_SCOPE)
            && state.peer_codes.lock().unwrap().remove(subject)
        {
            let bearer = state.mint("peer");
            state.peer_bearers.lock().unwrap().insert(bearer.clone());
            (bearer, PREVIEW_SCOPE)
        } else {
            return unauthorized();
        }
    };
    Json(json!({
        "access_token": access_token, "token_type": "Bearer",
        "issued_token_type": "urn:ietf:params:oauth:token-type:access_token",
        "expires_in": 2_592_000, "scope": scope,
    }))
    .into_response()
}

async fn session(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Json<Value> {
    if bearer(&headers) == Some(state.root_bearer.as_str()) {
        let scopes: Vec<_> = ROOT_SCOPE.split(' ').collect();
        Json(json!({ "authenticated": true, "sessionId": "root", "scopes": scopes }))
    } else {
        Json(json!({ "authenticated": false }))
    }
}

async fn rpc_ticket(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    let Some(bearer) = bearer(&headers) else {
        return unauthorized();
    };
    if bearer != state.root_bearer && !state.peer_bearers.lock().unwrap().contains(bearer) {
        return unauthorized();
    }
    let ticket = state.mint("rpc");
    state.rpc_tickets.lock().unwrap().insert(ticket.clone());
    Json(json!({ "ticket": ticket, "expiresAt": "2099-01-01T00:00:00Z" })).into_response()
}

async fn media_ticket(State(state): State<Arc<FakeState>>, headers: HeaderMap) -> Response {
    let Some(bearer) = bearer(&headers) else {
        return unauthorized();
    };
    if !state.peer_bearers.lock().unwrap().contains(bearer) {
        return unauthorized();
    }
    let ticket = state.mint("media");
    state.media_tickets.lock().unwrap().insert(ticket.clone());
    Json(json!({ "ticket": ticket, "expiresAt": "2099-01-01T00:00:00Z" })).into_response()
}

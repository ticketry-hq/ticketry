//! Fakes shared by this crate's tests: a shell-script `t3` and an in-process
//! server speaking the slice of T3's HTTP and WebSocket protocol S2 uses.
//! Neither touches a real T3 home.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as RoutePath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::host_config::{ChatHostConfig, SupervisorTiming};

const FAKE_T3: &str = r#"#!/bin/sh
STATE="__STATE__"
echo "$*" >> "$STATE/invocations"
next() { n=$(cat "$STATE/$1" 2>/dev/null || echo 0); n=$((n+1)); echo $n > "$STATE/$1"; echo $n; }
record() {
  mkdir -p "$T3CODE_HOME/userdata"
  printf '{"version":1,"pid":%s,"host":"127.0.0.1","port":%s,"origin":"http://127.0.0.1:%s","serverVersion":"0.1.14","ownerId":"o"}' \
    "$1" "$2" "$2" > "$T3CODE_HOME/userdata/server-runtime.json"
}
case "$1" in
  env-dump) echo "$*" > "$STATE/env-dump.args"; env > "$STATE/env-dump.env"; exit 0 ;;
  serve)
    echo "$*" > "$STATE/serve.args"; env > "$STATE/serve.env"
    echo to-stderr >&2; echo to-stdout
    next serve-count > /dev/null
    mode=$(cat "$STATE/serve-mode" 2>/dev/null || echo run)
    if [ -f "$STATE/serve-exit" ]; then exit "$(cat "$STATE/serve-exit")"; fi
    case "$mode" in
      race78) sleep 600 & echo $! >> "$STATE/pids"; record $! "$3"; exit 78 ;;
      exit78) exit 78 ;;
    esac
    echo $$ >> "$STATE/pids"
    record $$ "$3"
    exec sleep 600 ;;
  auth)
    echo "$*" > "$STATE/auth.args"
    case "$2 $3" in
      "session issue")
        if [ -f "$STATE/issue-exit" ]; then echo leaked-output; exit "$(cat "$STATE/issue-exit")"; fi
        n=$(next issue-count)
        printf '{"sessionId":"sess-%s","token":"tok-%s","method":"bearer","scopes":[],"expiresAt":"x"}\n' "$n" "$n" ;;
      "session revoke") exit 0 ;;
      "pairing create") printf '{"id":"p","credential":"pair-secret+1","expiresAt":"x"}\n' ;;
      *) exit 2 ;;
    esac ;;
  *) exit 2 ;;
esac
"#;

/// A shell-script `t3` with its own state folder and data directory.
pub(crate) struct FakeT3 {
    root: tempfile::TempDir,
}

impl FakeT3 {
    pub(crate) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::create_dir_all(root.path().join("data")).unwrap();
        let script = root.path().join("t3");
        std::fs::write(
            &script,
            FAKE_T3.replace("__STATE__", state.to_str().unwrap()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self { root }
    }

    pub(crate) fn executable(&self) -> PathBuf {
        self.root.path().join("t3")
    }

    pub(crate) fn data_dir(&self) -> PathBuf {
        self.root.path().join("data")
    }

    /// A configuration on `port` with test-speed timing and a managed-policy
    /// path inside this fake's folder.
    pub(crate) fn config(&self, port: u16) -> ChatHostConfig {
        let mut config = ChatHostConfig::new(self.executable(), port, &self.data_dir()).unwrap();
        config.managed_policy_path = self.root.path().join("managed-policy.plist");
        config.timing = SupervisorTiming {
            health_interval: Duration::from_millis(50),
            failed_polls_before_restart: 3,
            restart_base_delay: Duration::from_millis(10),
            restart_max_delay: Duration::from_millis(40),
            max_restart_attempts: 5,
            give_up_probe: Duration::from_secs(600),
            ready_timeout: Duration::from_secs(5),
            descriptor_timeout: Duration::from_millis(500),
            session_reissue_after: Duration::from_secs(3600),
        };
        config
    }

    pub(crate) fn managed_policy(&self) -> PathBuf {
        self.root.path().join("managed-policy.plist")
    }

    fn state(&self, name: &str) -> PathBuf {
        self.root.path().join("state").join(name)
    }

    pub(crate) fn set(&self, name: &str, value: &str) {
        std::fs::write(self.state(name), value).unwrap();
    }

    pub(crate) fn clear(&self, name: &str) {
        let _ = std::fs::remove_file(self.state(name));
    }

    pub(crate) fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.state(name)).unwrap_or_default()
    }

    pub(crate) fn invocations(&self) -> Vec<String> {
        self.read("invocations")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn serve_count(&self) -> u32 {
        self.read("serve-count").trim().parse().unwrap_or(0)
    }
}

impl Drop for FakeT3 {
    /// Kills every fake sidecar this fake started: they are `sleep`s.
    fn drop(&mut self) {
        for pid in self
            .read("pids")
            .lines()
            .filter_map(|l| l.trim().parse::<i32>().ok())
        {
            // SAFETY: these pids were written by this fake's own script.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

/// Writes a runtime record for `pid` on `port` into `config`'s T3 home.
pub(crate) fn write_runtime_record(config: &ChatHostConfig, pid: u32, port: u16) {
    let path = config.runtime_record_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        json!({"version": 1, "pid": pid, "host": "127.0.0.1", "port": port,
               "origin": format!("http://127.0.0.1:{port}"), "serverVersion": "0.1.14"})
        .to_string(),
    )
    .unwrap();
}

/// What the fake server answers and what it was sent.
#[derive(Default)]
pub(crate) struct FakeServerState {
    pub(crate) version: Mutex<String>,
    pub(crate) unhealthy: AtomicBool,
    pub(crate) refuse_ws: AtomicBool,
    pub(crate) requests: Mutex<Vec<(String, Value)>>,
    pub(crate) client_frames: Mutex<Vec<Value>>,
    /// A chat-capable T3 (threads, projects, launches); S3 launch tests set it.
    pub(crate) chat: Mutex<Option<Arc<crate::test_chat_fake::ChatFake>>>,
    /// The sign-in routes (Phase 6 attached server).
    pub(crate) auth: crate::test_auth_fake::AuthFake,
    /// Every request's path and whether it carried an Authorization header.
    pub(crate) seen: Mutex<Vec<(String, bool)>>,
}

async fn record_seen(
    State(state): State<Arc<FakeServerState>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    state.seen.lock().unwrap().push((
        request.uri().path().to_owned(),
        request.headers().contains_key("authorization"),
    ));
    next.run(request).await
}

fn chat_of(state: &FakeServerState) -> Option<Arc<crate::test_chat_fake::ChatFake>> {
    state.chat.lock().unwrap().clone()
}

pub(crate) struct FakeServer {
    port: u16,
    pub(crate) state: Arc<FakeServerState>,
    task: tokio::task::JoinHandle<()>,
}

impl FakeServer {
    pub(crate) async fn start() -> Self {
        let state = Arc::new(FakeServerState::default());
        *state.version.lock().unwrap() = "0.1.14".to_owned();
        let router = Router::new()
            .route("/.well-known/t3/environment", get(environment))
            .route("/api/auth/websocket-ticket", post(ticket))
            .route("/api/orchestration/threads/{id}", get(thread))
            .route("/api/orchestration/shell", get(shell))
            .route("/api/projects", get(projects))
            .route("/api/projects/mutate", post(project_mutate))
            .route("/ws", get(socket))
            .merge(crate::test_auth_fake::routes())
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                record_seen,
            ))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self { port, state, task }
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub(crate) fn set_version(&self, version: &str) {
        *self.state.version.lock().unwrap() = version.to_owned();
    }

    pub(crate) fn requests(&self) -> Vec<(String, Value)> {
        self.state.requests.lock().unwrap().clone()
    }

    /// Each request's path and whether it carried a credential header.
    pub(crate) fn seen(&self) -> Vec<(String, bool)> {
        self.state.seen.lock().unwrap().clone()
    }

    pub(crate) fn client_frames(&self) -> Vec<Value> {
        self.state.client_frames.lock().unwrap().clone()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get("authorization")?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?;
    (token.starts_with("tok-") && token != "tok-expired").then(|| token.to_owned())
}

async fn environment(State(state): State<Arc<FakeServerState>>) -> Response {
    if state.unhealthy.load(Ordering::SeqCst) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let version = state.version.lock().unwrap().clone();
    let environment = state.auth.environment_id.lock().unwrap().clone();
    let protocol = state.auth.protocol.lock().unwrap().unwrap_or(2);
    Json(
        json!({"environmentId": environment.as_deref().unwrap_or("env-fake"), "label": "fake",
                "serverVersion": version, "orchestrationProtocolVersion": protocol,
                "databaseMigration": 130}),
    )
    .into_response()
}

async fn ticket(headers: HeaderMap) -> Response {
    match bearer(&headers) {
        Some(token) => {
            Json(json!({"ticket": format!("tk-{token}"), "expiresAt": "x"})).into_response()
        }
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

async fn thread(
    State(state): State<Arc<FakeServerState>>,
    headers: HeaderMap,
    RoutePath(id): RoutePath<String>,
) -> Response {
    if bearer(&headers).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(chat) = chat_of(&state) {
        if let Some(delay) = chat.read_delay() {
            tokio::time::sleep(delay).await;
        }
        return chat.thread(&id);
    }
    if id == "present" {
        Json(json!({"snapshotSequence": 1, "projection": {"thread":
            {"id": id, "archivedAt": null, "deletedAt": null}, "runs": []}}))
        .into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"code": "not_found", "reason": "thread_not_found"})),
        )
            .into_response()
    }
}

async fn shell(State(state): State<Arc<FakeServerState>>, headers: HeaderMap) -> Response {
    match (bearer(&headers), chat_of(&state)) {
        (Some(_), Some(chat)) => {
            if let Some(delay) = chat.read_delay() {
                tokio::time::sleep(delay).await;
            }
            chat.shell()
        }
        (None, _) => StatusCode::UNAUTHORIZED.into_response(),
        (_, None) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn projects(State(state): State<Arc<FakeServerState>>, headers: HeaderMap) -> Response {
    match (bearer(&headers), chat_of(&state)) {
        (Some(_), Some(chat)) => chat.projects(),
        (None, _) => StatusCode::UNAUTHORIZED.into_response(),
        (_, None) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn project_mutate(
    State(state): State<Arc<FakeServerState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    match (bearer(&headers), chat_of(&state)) {
        (Some(_), Some(chat)) => chat.mutate_project(&body),
        (None, _) => StatusCode::UNAUTHORIZED.into_response(),
        (_, None) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn socket(
    State(state): State<Arc<FakeServerState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    upgrade: WebSocketUpgrade,
) -> Response {
    if query.get("orchestrationProtocol").map(String::as_str) != Some("2") {
        return StatusCode::UPGRADE_REQUIRED.into_response();
    }
    let ticket_ok = query
        .get("wsTicket")
        .is_some_and(|t| t.starts_with("tk-tok-"));
    if !ticket_ok || state.refuse_ws.load(Ordering::SeqCst) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    upgrade.on_upgrade(move |socket| serve_socket(socket, state))
}

async fn send(socket: &mut WebSocket, frame: Value) -> bool {
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .is_ok()
}

/// Answers by request tag: `test.chunks` streams two chunks, `test.fail` and
/// `test.die` fail, `test.ping` pings first, `test.silent` never answers,
/// `test.close` drops the socket; anything else succeeds with an echo of its
/// payload.
async fn serve_socket(mut socket: WebSocket, state: Arc<FakeServerState>) {
    while let Some(Ok(message)) = socket.recv().await {
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(frame) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        state.client_frames.lock().unwrap().push(frame.clone());
        if frame["_tag"] != "Request" {
            continue;
        }
        let id = frame["id"].clone();
        let tag = frame["tag"].as_str().unwrap_or_default().to_owned();
        state
            .requests
            .lock()
            .unwrap()
            .push((tag.clone(), frame["payload"].clone()));
        let success = |value: Value| {
            json!({"_tag": "Exit", "requestId": id,
            "exit": {"_tag": "Success", "value": value}})
        };
        let failure = |cause: Value| {
            json!({"_tag": "Exit", "requestId": id,
            "exit": {"_tag": "Failure", "cause": [cause]}})
        };
        let chat = chat_of(&state).and_then(|chat| chat.answer(&tag, &frame["payload"]));
        let reply = match (chat, tag.as_str()) {
            (Some(crate::test_chat_fake::ChatAnswer::Reply(value)), _) => success(value),
            (Some(crate::test_chat_fake::ChatAnswer::Refuse(message)), _) => {
                failure(json!({"_tag": "Fail", "error":
                    {"_tag": "OrchestrationV2DispatchCommandError", "message": message}}))
            }
            (
                Some(
                    answer @ (crate::test_chat_fake::ChatAnswer::DispatchRefusal(_)
                    | crate::test_chat_fake::ChatAnswer::PreviouslyRejected(_)),
                ),
                _,
            ) => failure(dispatch_refusal(&frame["payload"], answer)),
            (Some(crate::test_chat_fake::ChatAnswer::Drop), _) => break,
            (Some(crate::test_chat_fake::ChatAnswer::Die(defect)), _) => {
                failure(json!({"_tag": "Die", "defect": defect}))
            }
            (None, tag) => match tag {
                "test.silent" => continue,
                "test.close" => break,
                "test.chunks" => {
                    for value in [1, 2] {
                        send(
                            &mut socket,
                            json!({"_tag": "Chunk", "requestId": id, "values": [value]}),
                        )
                        .await;
                    }
                    success(json!("chunked"))
                }
                "test.ping" => {
                    send(&mut socket, json!({"_tag": "Ping"})).await;
                    success(json!("pinged"))
                }
                "test.fail" => failure(json!({"_tag": "Fail", "error":
                {"_tag": "OrchestrationV2DispatchCommandError", "message": "Thread exists."}})),
                "test.die" => failure(json!({"_tag": "Die", "defect": "Missing key"})),
                "server.updateSettings" => {
                    success(json!({"continueThreadsAfterServerUpdate": false}))
                }
                _ => success(json!({"echo": frame["payload"]})),
            },
        };
        if !send(&mut socket, reply).await {
            break;
        }
    }
}

fn dispatch_refusal(payload: &Value, answer: crate::test_chat_fake::ChatAnswer) -> Value {
    use crate::test_chat_fake::ChatAnswer;
    let command_id = payload["commandId"].as_str().unwrap_or_default();
    let kind = payload["type"].as_str().unwrap_or_default();
    let (detail, cause) = match answer {
        ChatAnswer::DispatchRefusal(detail) => {
            let cause = json!({
                "name": "OrchestratorDispatchError",
                "message": format!("Failed to dispatch orchestration command {kind} ({command_id})."),
                "cause": detail,
            });
            (detail, cause)
        }
        ChatAnswer::PreviouslyRejected(detail) => {
            let cause =
                json!({"name": "OrchestratorCommandPreviouslyRejectedError", "message": detail});
            (detail, cause)
        }
        _ => unreachable!("expected a dispatch refusal"),
    };
    json!({"_tag": "Fail", "error": {
        "_tag": "OrchestrationV2DispatchCommandError",
        "commandId": command_id,
        "commandType": kind,
        "message": detail,
        "detail": detail,
        "cause": cause,
    }})
}

/// Polls `probe` every 20 ms until it is true or `limit` passes.
pub(crate) async fn eventually(limit: Duration, mut probe: impl FnMut() -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + limit;
    while tokio::time::Instant::now() < deadline {
        if probe() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    probe()
}

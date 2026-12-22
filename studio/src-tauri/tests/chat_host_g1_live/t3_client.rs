//! The harness's own T3 client: a second client beside the chat host, as a
//! person's browser would be.
//!
//! Bearers are minted through the guarded `t3` wrapper and held in memory
//! only; nothing here prints, logs or saves a bearer, a WebSocket ticket or
//! a connect URL. [`T3Client::redact`] scrubs them from any text the harness
//! records.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

const OPERATE: [&str; 2] = ["orchestration:read", "orchestration:operate"];
// `server.getSettings` needs `orchestration:read` as well.
const ADMIN: [&str; 3] = ["orchestration:read", "settings:write", "providers:manage"];

/// A bearer the harness minted. Never formatted.
struct Bearer(String);

impl std::fmt::Debug for Bearer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bearer(<redacted>)")
    }
}

#[derive(Debug)]
pub struct T3Client {
    origin: String,
    operate: Bearer,
    admin: Bearer,
    http: reqwest::Client,
}

/// Mints one session through the guard: `T3CODE_HOME` names the scratch home,
/// which the guard checks before it runs `t3`. Only the JSON's `token` is kept.
fn mint(guard: &Path, home: &Path, scopes: &[&str], label: &str) -> Bearer {
    let mut command = Command::new(guard);
    command.args([
        "auth", "session", "issue", "--json", "--ttl", "1h", "--label", label,
    ]);
    for scope in scopes {
        command.args(["--scope", scope]);
    }
    let output = command
        .arg("--base-dir")
        .arg(home)
        .current_dir(home)
        .env("T3CODE_HOME", home)
        .env("T3CODE_TELEMETRY_ENABLED", "false")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("run the guarded t3 to mint a harness session");
    assert!(output.status.success(), "the guarded t3 refused to mint");
    let answer: Value = serde_json::from_slice(&output.stdout).expect("the session answer is JSON");
    Bearer(
        answer["token"]
            .as_str()
            .expect("the session answer has a token")
            .to_owned(),
    )
}

impl T3Client {
    pub fn new(guard: &Path, home: &Path, port: u16) -> Self {
        Self {
            origin: format!("http://127.0.0.1:{port}"),
            operate: mint(guard, home, &OPERATE, "g1-harness-op"),
            admin: mint(guard, home, &ADMIN, "g1-harness-admin"),
            http: reqwest::Client::new(),
        }
    }

    /// Scrubs every secret this client holds from `text`.
    pub fn redact(&self, text: &str) -> String {
        text.replace(&self.operate.0, "<bearer>")
            .replace(&self.admin.0, "<bearer>")
    }

    async fn get(&self, path: &str) -> Value {
        let response = self
            .http
            .get(format!("{}{path}", self.origin))
            .header("authorization", format!("Bearer {}", self.operate.0))
            .header("x-t3-orchestration-protocol", "2")
            .send()
            .await
            .expect("reach the chat host");
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        assert!(status.is_success(), "GET {path} answered {status}");
        serde_json::from_str(&body).unwrap_or(Value::Null)
    }

    /// `GET /api/orchestration/threads/<id>`: the thread's projection. The
    /// id is one encoded segment (a delegated child's holds `:` and `%`).
    pub async fn thread(&self, thread_id: &str) -> Value {
        let thread_id = thread_id.replace('%', "%25").replace(':', "%3A");
        self.get(&format!("/api/orchestration/threads/{thread_id}"))
            .await
    }

    /// `GET /api/orchestration/shell`: every thread, archived ones included.
    pub async fn shell(&self) -> Value {
        self.get("/api/orchestration/shell").await
    }

    /// One RPC over a fresh connection; the answer is the raw `exit`.
    pub async fn call(&self, tag: &str, payload: Value) -> Value {
        self.call_as(&self.operate, tag, payload).await
    }

    /// One RPC with the settings bearer.
    pub async fn admin_call(&self, tag: &str, payload: Value) -> Value {
        self.call_as(&self.admin, tag, payload).await
    }

    /// The settings answer. Its run-server entries carry grants in their
    /// env: never record it; record [`Self::server_names`] instead.
    async fn settings(&self) -> Value {
        let exit = self.admin_call("server.getSettings", json!({})).await;
        exit["value"].clone()
    }

    /// Every MCP server name in the settings with its `enabled` flag: the
    /// only part of the settings the harness records.
    pub async fn server_names(&self) -> BTreeMap<String, bool> {
        let settings = self.settings().await;
        settings
            .get("mcpServers")
            .or_else(|| settings.pointer("/settings/mcpServers"))
            .and_then(Value::as_object)
            .map(|servers| {
                servers
                    .iter()
                    .map(|(name, entry)| (name.clone(), entry["enabled"] == true))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Patches the settings' MCP servers; answers whether T3 accepted it.
    pub async fn patch_servers(&self, servers: Value) -> bool {
        let exit = self
            .admin_call(
                "server.updateSettings",
                json!({"patch": {"mcpServers": servers}}),
            )
            .await;
        exit["_tag"] == "Success"
    }

    /// `orchestration.getTurnItem`: one item with its output, which the
    /// thread projection omits.
    pub async fn turn_item(&self, thread_id: &str, item_id: &str) -> Value {
        let exit = self
            .call(
                "orchestration.getTurnItem",
                json!({"threadId": thread_id, "itemId": item_id}),
            )
            .await;
        exit["value"]["item"].clone()
    }

    /// Sends a person's message to `thread_id` and starts its run.
    pub async fn dispatch(&self, thread_id: &str, text: &str) -> Value {
        let id = uuid::Uuid::new_v4().simple().to_string();
        self.call(
            "orchestration.dispatchCommand",
            json!({
                "commandId": format!("g1-cmd-{id}"),
                "type": "message.dispatch",
                "createdBy": "user",
                "creationSource": "server",
                "threadId": thread_id,
                "attachments": [],
                "messageId": format!("g1-msg-{id}"),
                "text": text,
                "dispatchMode": {"type": "start_immediately"},
            }),
        )
        .await
    }

    async fn call_as(&self, bearer: &Bearer, tag: &str, payload: Value) -> Value {
        let ticket: Value = self
            .http
            .post(format!("{}/api/auth/websocket-ticket", self.origin))
            .header("authorization", format!("Bearer {}", bearer.0))
            .send()
            .await
            .expect("reach the chat host for a ticket")
            .json()
            .await
            .expect("the ticket answer is JSON");
        let ticket = ticket["ticket"].as_str().expect("a WebSocket ticket");
        let url = reqwest::Url::parse_with_params(
            &format!("{}/ws", self.origin.replacen("http", "ws", 1)),
            &[("orchestrationProtocol", "2"), ("wsTicket", ticket)],
        )
        .expect("the connect URL parses");
        let (stream, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .expect("connect to the chat host");
        let (mut sink, mut source) = stream.split();
        let request = json!({"_tag": "Request", "id": "1", "tag": tag, "payload": payload,
                             "headers": []});
        sink.send(Message::text(request.to_string()))
            .await
            .expect("send the request");
        let (replies, mut outgoing) = mpsc::unbounded_channel::<Value>();
        let (done, exit) = oneshot::channel::<Value>();
        let done = Arc::new(Mutex::new(Some(done)));
        let reader = tokio::spawn({
            let done = done.clone();
            async move {
                while let Some(Ok(message)) = source.next().await {
                    let Message::Text(text) = message else {
                        continue;
                    };
                    let Ok(frames) = serde_json::from_str::<Value>(text.as_str()) else {
                        continue;
                    };
                    let frames = match frames {
                        Value::Array(frames) => frames,
                        frame => vec![frame],
                    };
                    for frame in frames {
                        match frame["_tag"].as_str() {
                            Some("Exit") if frame["requestId"] == "1" => {
                                if let Some(done) = done.lock().unwrap().take() {
                                    let _ = done.send(frame["exit"].clone());
                                }
                            }
                            Some("Chunk") => {
                                let _ = replies.send(json!({"_tag": "Ack",
                                    "requestId": frame["requestId"]}));
                            }
                            Some("Ping") => {
                                let _ = replies.send(json!({"_tag": "Pong"}));
                            }
                            _ => {}
                        }
                    }
                }
            }
        });
        let writer = tokio::spawn(async move {
            while let Some(frame) = outgoing.recv().await {
                if sink.send(Message::text(frame.to_string())).await.is_err() {
                    break;
                }
            }
        });
        let exit = tokio::time::timeout(std::time::Duration::from_secs(60), exit)
            .await
            .unwrap_or_else(|_| panic!("{tag} answered within a minute"))
            .unwrap_or(Value::Null);
        reader.abort();
        writer.abort();
        exit
    }
}

/// The scratch T3 home under the live data directory.
pub fn t3_home(data_dir: &Path) -> PathBuf {
    data_dir.join("chat-host").join("t3-home")
}

/// Every thread in a shell snapshot, keyed by id.
pub fn shell_threads(shell: &Value) -> HashMap<String, Value> {
    let threads = shell
        .pointer("/threads")
        .or_else(|| shell.pointer("/snapshot/threads"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    threads
        .into_iter()
        .filter_map(|thread| Some((thread["id"].as_str()?.to_owned(), thread)))
        .collect()
}

use super::Connection;
use serde_json::{json, Value};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const MAX_MESSAGE: usize = 64 * 1024;
const MAX_TOTAL: Duration = Duration::from_secs(15);

pub(super) async fn probe(connection: Connection) -> Result<(), &'static str> {
    let mut command = Command::new(connection.command);
    if !connection.inherit_env {
        command.env_clear();
    }
    command
        .args(connection.args)
        .envs(connection.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(cwd) = connection.cwd {
        command.current_dir(cwd);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.as_std_mut().process_group(0);
    }
    let child = command.spawn().map_err(|_| "spawn_failed")?;
    let mut guard = ProbeProcess(Some(child));
    let child = guard.0.as_mut().unwrap();
    let mut input = child.stdin.take().ok_or("transport_failed")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("transport_failed")?);
    let exchange = async {
        let startup = async {
            send(&mut input, json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
                "protocolVersion":"2024-11-05", "capabilities":{}, "clientInfo":{"name":"ticketry-connection-check", "version":"1"}
            }})).await?;
            let initialized = response(&mut output, 1).await?;
            if !matches!(
                initialized.get("protocolVersion").and_then(Value::as_str),
                Some("2024-11-05" | "2025-03-26" | "2025-06-18")
            ) || !initialized
                .get("capabilities")
                .is_some_and(Value::is_object)
                || !initialized.get("serverInfo").is_some_and(|info| {
                    info.get("name").is_some_and(Value::is_string)
                        && info.get("version").is_some_and(Value::is_string)
                })
            {
                return Err("invalid_initialize_response");
            }
            send(
                &mut input,
                json!({"jsonrpc":"2.0", "method":"notifications/initialized"}),
            )
            .await
        };
        timeout(connection.startup_timeout, startup)
            .await
            .map_err(|_| "timeout")??;
        let heartbeat = async {
            send(&mut input, json!({"jsonrpc":"2.0", "id":2, "method":"tools/call", "params":{"name":"mcp_ping", "arguments":{}}})).await?;
            let result = response(&mut output, 2).await?;
            if result.get("isError") == Some(&Value::Bool(true)) {
                return Err("heartbeat_failed");
            }
            let payload = result
                .get("structuredContent")
                .cloned()
                .or_else(|| {
                    result.get("content")?.as_array()?.iter().find_map(|item| {
                        (item.get("type")?.as_str()? == "text")
                            .then(|| {
                                serde_json::from_str::<Value>(item.get("text")?.as_str()?).ok()
                            })
                            .flatten()
                    })
                })
                .ok_or("invalid_heartbeat_response")?;
            if payload.get("status") != Some(&json!("ok"))
                || payload.get("server") != Some(&json!("ticketry"))
            {
                return Err("invalid_heartbeat_response");
            }
            Ok(())
        };
        timeout(connection.tool_timeout, heartbeat)
            .await
            .map_err(|_| "timeout")?
    };
    let result = timeout(MAX_TOTAL, exchange).await.unwrap_or(Err("timeout"));
    drop(input);
    drop(output);
    guard.cleanup().await;
    result
}

async fn send(input: &mut ChildStdin, message: Value) -> Result<(), &'static str> {
    let mut bytes = serde_json::to_vec(&message).map_err(|_| "transport_failed")?;
    bytes.push(b'\n');
    input
        .write_all(&bytes)
        .await
        .map_err(|_| "transport_failed")
}
async fn response(output: &mut BufReader<ChildStdout>, id: u64) -> Result<Value, &'static str> {
    for _ in 0..32 {
        let mut bytes = Vec::new();
        loop {
            let available = output.fill_buf().await.map_err(|_| "transport_failed")?;
            if available.is_empty() {
                return Err("connection_closed");
            }
            let length = available
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(available.len(), |i| i + 1);
            if bytes.len() + length > MAX_MESSAGE {
                return Err("response_too_large");
            }
            bytes.extend_from_slice(&available[..length]);
            let ended = bytes.last() == Some(&b'\n');
            output.consume(length);
            if ended {
                break;
            }
        }
        let message: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_response")?;
        if message.get("jsonrpc") != Some(&json!("2.0")) {
            return Err("invalid_response");
        }
        if message.get("id") == Some(&json!(id)) {
            if message.get("error").is_some() {
                return Err("heartbeat_failed");
            }
            return message.get("result").cloned().ok_or("invalid_response");
        }
        if message.get("id").is_some() || !message.get("method").is_some_and(Value::is_string) {
            return Err("invalid_response");
        }
    }
    Err("invalid_response")
}

// A separate process group also contains descendants of wrappers. Drop runs on
// cancellation, and Tokio reaps the direct child after kill_on_drop or wait.
struct ProbeProcess(Option<Child>);
impl ProbeProcess {
    fn kill_tree(&mut self) {
        if let Some(child) = self.0.as_mut() {
            #[cfg(unix)]
            if let Some(id) = child.id() {
                unsafe {
                    libc::kill(-(id as i32), libc::SIGKILL);
                }
            }
            let _ = child.start_kill();
        }
    }
    async fn cleanup(&mut self) {
        self.kill_tree();
        if let Some(mut child) = self.0.take() {
            let _ = child.wait().await;
        }
    }
}
impl Drop for ProbeProcess {
    fn drop(&mut self) {
        self.kill_tree();
        if let (Some(mut child), Ok(runtime)) =
            (self.0.take(), tokio::runtime::Handle::try_current())
        {
            runtime.spawn(async move {
                let _ = child.wait().await;
            });
        }
    }
}

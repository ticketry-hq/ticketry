//! The child process a title client talks to: spawning it, one JSON-RPC
//! exchange at a time over its pipes, and noticing that it exited.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use crate::CodexAppServerError;

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);

/// One initialized-or-not `codex app-server --stdio` child and its pipes.
pub(crate) struct Connection {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    failure_logged: bool,
    pub(crate) served_request: bool,
}

impl Connection {
    pub(crate) fn has_exited(&mut self) -> Result<bool, CodexAppServerError> {
        self.child
            .try_wait()
            .map(|status| status.is_some())
            .map_err(|error| CodexAppServerError::transport(error.to_string()))
    }

    pub(crate) async fn spawn(executable: &Path) -> Result<Self, CodexAppServerError> {
        let mut command = Command::new(executable);
        // The empty table merges rather than replacing user configuration.
        command.args(["app-server", "--stdio", "-c", "mcp_servers={}"]);
        if let Some(mcp_override) = crate::mcp_configuration::user_mcp_override()? {
            command.args(["-c", &mcp_override]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| CodexAppServerError::transport(error.to_string()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| CodexAppServerError::transport("app-server stdin was not piped"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| CodexAppServerError::transport("app-server stdout was not piped"))?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            failure_logged: false,
            served_request: false,
        })
    }

    pub(crate) fn log_failure(&mut self, error: &CodexAppServerError) {
        if !self.failure_logged {
            eprintln!("Ticketry could not complete a Codex thread request: {error}");
            self.failure_logged = true;
        }
    }

    pub(crate) async fn request(
        &mut self,
        request_id: u64,
        method: &'static str,
        params: Value,
    ) -> Result<Value, CodexAppServerError> {
        tokio::time::timeout(
            RESPONSE_TIMEOUT,
            self.request_without_timeout(request_id, method, params),
        )
        .await
        .map_err(|_| CodexAppServerError::timeout(method))?
    }

    async fn request_without_timeout(
        &mut self,
        request_id: u64,
        method: &'static str,
        params: Value,
    ) -> Result<Value, CodexAppServerError> {
        let request = json!({"id": request_id, "method": method, "params": params});
        let mut bytes = serde_json::to_vec(&request)
            .map_err(|error| CodexAppServerError::protocol(error.to_string()))?;
        bytes.push(b'\n');
        self.stdin
            .write_all(&bytes)
            .await
            .map_err(|error| CodexAppServerError::transport(error.to_string()))?;
        self.stdin
            .flush()
            .await
            .map_err(|error| CodexAppServerError::transport(error.to_string()))?;

        loop {
            let mut line = String::new();
            let read = self
                .stdout
                .read_line(&mut line)
                .await
                .map_err(|error| CodexAppServerError::transport(error.to_string()))?;
            if read == 0 {
                return Err(CodexAppServerError::transport(
                    "app-server closed stdout before replying",
                ));
            }
            let response: Value = serde_json::from_str(&line)
                .map_err(|error| CodexAppServerError::protocol(error.to_string()))?;
            if response.get("id") != Some(&json!(request_id)) {
                continue;
            }
            if let Some(error) = response.get("error") {
                let error: RpcError = serde_json::from_value(error.clone())
                    .map_err(|error| CodexAppServerError::protocol(error.to_string()))?;
                return Err(CodexAppServerError::provider(error.code, error.message));
            }
            return response
                .get("result")
                .cloned()
                .ok_or_else(|| CodexAppServerError::protocol("app-server response has no result"));
        }
    }
}

#[derive(Deserialize)]
struct RpcError {
    code: Option<i64>,
    message: String,
}

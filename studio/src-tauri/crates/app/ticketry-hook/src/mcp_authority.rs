use std::io;

use serde_json::{json, Value};

use crate::cli::McpMode;

pub fn handshake(mode: McpMode) -> io::Result<Value> {
    match mode {
        McpMode::Global => Ok(json!({"ticketry_mcp_auth": 1, "mode": "global"})),
        McpMode::Run { agent_run_id } => {
            let authorization = std::env::var("TICKETRY_MCP_AUTHORIZATION")
                .ok()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "TICKETRY_MCP_AUTHORIZATION is required",
                    )
                })?;
            let mut envelope = json!({
                "ticketry_mcp_auth": 1,
                "mode": "run",
                "agent_run_id": agent_run_id,
                "authorization": authorization,
            });
            // The folder the provider started this bridge in. Ticketry records
            // it with the run's first handshake and checks it against the
            // run's worktree; an unreadable folder is simply not sent.
            if let Some(cwd) = bridge_folder() {
                envelope["cwd"] = json!(cwd);
            }
            Ok(envelope)
        }
    }
}

fn bridge_folder() -> Option<String> {
    let folder = std::env::current_dir().ok()?;
    let folder = folder.canonicalize().unwrap_or(folder);
    folder.to_str().map(str::to_owned)
}

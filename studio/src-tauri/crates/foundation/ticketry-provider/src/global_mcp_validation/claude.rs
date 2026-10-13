use super::{failed, skipped, Connection, GlobalMcpValidationOutcome};
use crate::{claude_state::state_file, GlobalMcpRegistrationContext};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub(super) fn configured(
    context: GlobalMcpRegistrationContext<'_>,
) -> Result<Connection, GlobalMcpValidationOutcome> {
    let path =
        state_file(context.config_file).map_err(|_| failed("configuration_path_unavailable"))?;
    let bytes = super::configuration::read(&path, "claude", context)?;
    let state: Value =
        serde_json::from_slice(&bytes).map_err(|_| failed("invalid_configuration"))?;
    let state = state
        .as_object()
        .ok_or_else(|| failed("invalid_configuration"))?;
    let servers = state
        .get("mcpServers")
        .map(|servers| {
            servers
                .as_object()
                .ok_or_else(|| failed("invalid_configuration"))
        })
        .transpose()?;
    let entry = servers
        .and_then(|servers| servers.get("ticketry"))
        .ok_or_else(|| skipped("configuration_missing"))?;
    let entry = entry
        .as_object()
        .ok_or_else(|| failed("invalid_configuration"))?;
    if entry.keys().any(|key| {
        !matches!(
            key.as_str(),
            "type" | "command" | "args" | "env" | "timeout"
        )
    }) {
        return Err(failed("unsupported_connection"));
    }
    if entry.get("type").is_some_and(|kind| kind != "stdio") || entry.get("url").is_some() {
        return Err(failed("unsupported_connection"));
    }
    let command = entry
        .get("command")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| failed("invalid_configuration"))?;
    let command = expand(command)?;
    let args = strings(entry.get("args"))?
        .iter()
        .map(|arg| expand(arg))
        .collect::<Result<_, _>>()?;
    let mut env = BTreeMap::new();
    if let Some(configured_env) = entry.get("env") {
        for (key, value) in configured_env
            .as_object()
            .ok_or_else(|| failed("invalid_configuration"))?
        {
            env.insert(
                key.into(),
                expand(
                    value
                        .as_str()
                        .ok_or_else(|| failed("invalid_configuration"))?,
                )?
                .into(),
            );
        }
    }
    Ok(Connection {
        command,
        args,
        env,
        inherit_env: true,
        cwd: None,
        startup_timeout: timeout_env("MCP_TIMEOUT", 10_000)?,
        tool_timeout: entry
            .get("timeout")
            .map(|value| {
                value
                    .as_u64()
                    .filter(|value| *value > 0)
                    .map(|value| Duration::from_millis(value.min(15_000)))
                    .ok_or_else(|| failed("invalid_configuration"))
            })
            .transpose()?
            .unwrap_or(timeout_env("MCP_TOOL_TIMEOUT", 60_000)?),
    })
}
fn strings(value: Option<&Value>) -> Result<Vec<String>, GlobalMcpValidationOutcome> {
    value
        .map(|value| {
            value
                .as_array()
                .ok_or_else(|| failed("invalid_configuration"))?
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .map(String::from)
                        .ok_or_else(|| failed("invalid_configuration"))
                })
                .collect()
        })
        .unwrap_or_else(|| Ok(Vec::new()))
}

// Claude expands ${NAME} and ${NAME:-fallback} in command, args and env.
// Resolve before launching and never include names or values in diagnostics.
fn expand(source: &str) -> Result<String, GlobalMcpValidationOutcome> {
    let mut output = String::new();
    let mut rest = source;
    while let Some(start) = rest.find("${") {
        output.push_str(&rest[..start]);
        let reference = &rest[start + 2..];
        let Some(end) = reference.find('}') else {
            output.push_str(&rest[start..]);
            return Ok(output);
        };
        let (name, fallback) = reference[..end]
            .split_once(":-")
            .map_or((&reference[..end], None), |(name, fallback)| {
                (name, Some(fallback))
            });
        if let Ok(value) = std::env::var(name) {
            output.push_str(&value);
        } else if let Some(fallback) = fallback {
            output.push_str(fallback);
        } else {
            return Err(failed("environment_unavailable"));
        }
        rest = &reference[end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

fn timeout_env(name: &str, default: u64) -> Result<Duration, GlobalMcpValidationOutcome> {
    let milliseconds = std::env::var(name)
        .ok()
        .map(|value| {
            value
                .parse::<u64>()
                .ok()
                .filter(|value| *value > 0)
                .ok_or_else(|| failed("invalid_configuration"))
        })
        .transpose()?
        .unwrap_or(default);
    Ok(Duration::from_millis(milliseconds.min(15_000)))
}

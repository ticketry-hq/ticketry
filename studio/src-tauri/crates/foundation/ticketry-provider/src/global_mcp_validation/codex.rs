use super::{failed, skipped, Connection, GlobalMcpValidationOutcome};
use crate::{trust::codex_config_file, GlobalMcpRegistrationContext};
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, time::Duration};
use toml_edit::{Item, TableLike, Value};

type Outcome = GlobalMcpValidationOutcome;

pub(super) fn configured(context: GlobalMcpRegistrationContext<'_>) -> Result<Connection, Outcome> {
    let path = codex_config_file(context.config_file)
        .map_err(|_| failed("configuration_path_unavailable"))?;
    let bytes = super::configuration::read(&path, "codex", context)?;
    let document = std::str::from_utf8(&bytes)
        .map_err(|_| failed("invalid_configuration"))?
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| failed("invalid_configuration"))?;
    super::codex_profile::ensure_base_connection(&document, &path, context)?;
    let servers = document
        .get("mcp_servers")
        .map(|servers| {
            servers
                .as_table_like()
                .ok_or_else(|| failed("invalid_configuration"))
        })
        .transpose()?;
    let entry = servers
        .and_then(|servers| servers.get("ticketry"))
        .ok_or_else(|| skipped("configuration_missing"))?
        .as_table_like()
        .ok_or_else(|| failed("invalid_configuration"))?;
    if entry.iter().any(|(key, _)| {
        !matches!(
            key,
            "command"
                | "args"
                | "env"
                | "env_vars"
                | "cwd"
                | "startup_timeout_sec"
                | "tool_timeout_sec"
                | "enabled"
                | "required"
                | "enabled_tools"
                | "disabled_tools"
                | "default_tools_approval_mode"
                | "tools"
        )
    }) {
        return Err(failed("unsupported_connection"));
    }
    if let Some(enabled) = entry.get("enabled") {
        match enabled.as_bool() {
            Some(false) => return Err(failed("connection_disabled")),
            Some(true) => {}
            None => return Err(failed("invalid_configuration")),
        }
    }
    if strings(entry.get("enabled_tools"))?
        .is_some_and(|tools| !tools.iter().any(|tool| tool == "mcp_ping"))
        || strings(entry.get("disabled_tools"))?
            .is_some_and(|tools| tools.iter().any(|tool| tool == "mcp_ping"))
    {
        return Err(failed("heartbeat_disallowed"));
    }
    validate_tool_settings(entry)?;
    let command = entry
        .get("command")
        .and_then(Item::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| failed("invalid_configuration"))?
        .into();
    let args = strings(entry.get("args"))?.unwrap_or_default();
    // Codex starts stdio servers with these default inherited variables, plus
    // explicitly forwarded names and configured overrides (rmcp-client utils).
    let mut env: BTreeMap<OsString, OsString> = [
        "HOME",
        "LOGNAME",
        "PATH",
        "SHELL",
        "USER",
        "__CF_USER_TEXT_ENCODING",
        "LANG",
        "LC_ALL",
        "TERM",
        "TMPDIR",
        "TZ",
    ]
    .into_iter()
    .filter_map(|key| std::env::var_os(key).map(|value| (key.into(), value)))
    .collect();
    if let Some(vars) = entry.get("env_vars") {
        for var in vars
            .as_array()
            .ok_or_else(|| failed("invalid_configuration"))?
        {
            let name = if let Some(name) = var.as_str() {
                name
            } else {
                let var = var
                    .as_inline_table()
                    .ok_or_else(|| failed("invalid_configuration"))?;
                if var
                    .get("source")
                    .is_some_and(|source| source.as_str() != Some("local"))
                {
                    return Err(failed("unsupported_connection"));
                }
                var.get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| failed("invalid_configuration"))?
            };
            if let Some(value) = std::env::var_os(name) {
                env.insert(name.into(), value);
            }
        }
    }
    // Codex forwards inherited custom CA paths independently of env_vars,
    // resolving relative inherited paths before applying explicit overrides.
    for key in [
        "CODEX_CA_CERTIFICATE",
        "SSL_CERT_FILE",
        "REQUESTS_CA_BUNDLE",
        "CURL_CA_BUNDLE",
        "NODE_EXTRA_CA_CERTS",
        "GIT_SSL_CAINFO",
        "CARGO_HTTP_CAINFO",
        "PIP_CERT",
        "BUNDLE_SSL_CA_CERT",
        "npm_config_cafile",
        "NPM_CONFIG_CAFILE",
    ] {
        if let Some(value) = std::env::var_os(key).filter(|value| !value.is_empty()) {
            env.insert(
                key.into(),
                std::path::absolute(value)
                    .map_err(|_| failed("environment_unavailable"))?
                    .into_os_string(),
            );
        }
    }
    if let Some(overrides) = entry.get("env") {
        for (name, value) in overrides
            .as_table_like()
            .ok_or_else(|| failed("invalid_configuration"))?
            .iter()
        {
            env.insert(
                name.into(),
                value
                    .as_str()
                    .ok_or_else(|| failed("invalid_configuration"))?
                    .into(),
            );
        }
    }
    // Provider MCP clients never pass internal launch authority to servers.
    env.retain(|name, _| {
        ![
            "CODEX_EXEC_SERVER_NOISE_AUTH_TOKEN",
            "NODE_REPL_AUTH_TOKEN",
            "CODEX_GUARDIAN_DECISIONS_API_KEY",
            "OPENAI_FEDERATION_RULE_ID",
            "OPENAI_IDENTITY_TOKEN_FILE",
            "OPENAI_WORKLOAD_IDENTITY_CONTEXT",
        ]
        .iter()
        .any(|restricted| {
            name.to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(restricted))
        })
    });
    let cwd = entry
        .get("cwd")
        .map(|value| {
            value
                .as_str()
                .map(PathBuf::from)
                .ok_or_else(|| failed("invalid_configuration"))
        })
        .transpose()?;
    Ok(Connection {
        command,
        args,
        env,
        inherit_env: false,
        cwd,
        startup_timeout: seconds(entry, "startup_timeout_sec", 10.)?,
        tool_timeout: seconds(entry, "tool_timeout_sec", 60.)?,
    })
}
fn strings(value: Option<&Item>) -> Result<Option<Vec<String>>, Outcome> {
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
        .transpose()
}
fn seconds(entry: &dyn TableLike, key: &str, default: f64) -> Result<Duration, Outcome> {
    let seconds = entry
        .get(key)
        .map(|value| {
            value
                .as_float()
                .or_else(|| value.as_integer().map(|value| value as f64))
                .ok_or_else(|| failed("invalid_configuration"))
        })
        .transpose()?
        .unwrap_or(default);
    if !seconds.is_finite() || seconds <= 0. {
        return Err(failed("invalid_configuration"));
    }
    Ok(Duration::from_secs_f64(seconds.min(15.)))
}

fn validate_tool_settings(entry: &dyn TableLike) -> Result<(), Outcome> {
    if entry
        .get("required")
        .is_some_and(|required| required.as_bool().is_none())
    {
        return Err(failed("invalid_configuration"));
    }
    approval(entry.get("default_tools_approval_mode"))?;
    if let Some(tools) = entry.get("tools") {
        for (_, settings) in tools
            .as_table_like()
            .ok_or_else(|| failed("invalid_configuration"))?
            .iter()
        {
            let settings = settings
                .as_table_like()
                .ok_or_else(|| failed("invalid_configuration"))?;
            if settings
                .iter()
                .any(|(key, _)| !matches!(key, "approval_mode" | "output_token_limit"))
            {
                return Err(failed("unsupported_connection"));
            }
            approval(settings.get("approval_mode"))?;
            if settings
                .get("output_token_limit")
                .is_some_and(|limit| limit.as_integer().is_none_or(|limit| limit <= 0))
            {
                return Err(failed("invalid_configuration"));
            }
        }
    }
    Ok(())
}
fn approval(value: Option<&Item>) -> Result<(), Outcome> {
    if value.is_some_and(|value| {
        !matches!(
            value.as_str(),
            Some("auto" | "prompt" | "writes" | "approve")
        )
    }) {
        return Err(failed("invalid_configuration"));
    }
    Ok(())
}

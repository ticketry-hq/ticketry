use super::{failed, GlobalMcpValidationOutcome};
use crate::GlobalMcpRegistrationContext;
use std::path::Path;
use toml_edit::DocumentMut;

// Standard Codex ConfigProfile has no MCP overrides. Ticketry also knows
// external <name>.config.toml run profiles. Refuse unsupported MCP-bearing
// selected layers rather than claim that a probe of the base is configured.
pub(super) fn ensure_base_connection(
    document: &DocumentMut,
    path: &Path,
    context: GlobalMcpRegistrationContext<'_>,
) -> Result<(), GlobalMcpValidationOutcome> {
    let Some(selected) = document.get("profile") else {
        return Ok(());
    };
    let name = selected
        .as_str()
        .filter(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .ok_or_else(|| failed("invalid_configuration"))?;
    let nested = document
        .get("profiles")
        .map(|profiles| {
            profiles
                .as_table_like()
                .ok_or_else(|| failed("invalid_configuration"))
        })
        .transpose()?
        .and_then(|profiles| profiles.get(name));
    if let Some(nested) = nested {
        let nested = nested
            .as_table_like()
            .ok_or_else(|| failed("invalid_configuration"))?;
        if nested.contains_key("mcp_servers") {
            return Err(failed("unsupported_connection"));
        }
    }
    let external = path
        .parent()
        .ok_or_else(|| failed("configuration_path_unavailable"))?
        .join(format!("{name}.config.toml"));
    match std::fs::symlink_metadata(&external) {
        Ok(_) => {
            let bytes = super::configuration::read(&external, "codex", context)?;
            let external = std::str::from_utf8(&bytes)
                .map_err(|_| failed("invalid_configuration"))?
                .parse::<DocumentMut>()
                .map_err(|_| failed("invalid_configuration"))?;
            if external.get("mcp_servers").is_some() {
                return Err(failed("unsupported_connection"));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if nested.is_none() {
                return Err(failed("invalid_configuration"));
            }
        }
        Err(_) => return Err(failed("configuration_read_failed")),
    }
    Ok(())
}

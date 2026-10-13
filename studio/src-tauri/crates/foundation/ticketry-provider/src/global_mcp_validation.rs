//! Disposable configured-provider probes. No socket assumption or configuration writes.
mod claude;
mod codex;
mod codex_profile;
mod configuration;
mod transport;

use crate::GlobalMcpRegistrationContext;
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, time::Duration};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GlobalMcpValidationOutcome {
    Connected,
    Failed { reason: &'static str },
    Skipped { reason: &'static str },
}

/// Check Claude's configured user-scope connection without modifying it.
pub async fn validate_claude_global_mcp(
    context: GlobalMcpRegistrationContext<'_>,
) -> GlobalMcpValidationOutcome {
    prepare(context, claude::configured).await
}

/// Check Codex's configured user-scope connection without modifying it.
pub async fn validate_codex_global_mcp(
    context: GlobalMcpRegistrationContext<'_>,
) -> GlobalMcpValidationOutcome {
    prepare(context, codex::configured).await
}

async fn prepare(
    context: GlobalMcpRegistrationContext<'_>,
    load: fn(GlobalMcpRegistrationContext<'_>) -> Result<Connection, GlobalMcpValidationOutcome>,
) -> GlobalMcpValidationOutcome {
    let hook_runner = context.hook_runner.to_path_buf();
    let data_directory = context.data_directory.to_path_buf();
    let config_file = context.config_file.map(PathBuf::from);
    let executable = context.executable.map(PathBuf::from);
    // Provider files and PATH discovery use blocking filesystem I/O. Keep it
    // off the app's async executor; only the bounded stdio exchange runs there.
    let connection = tokio::task::spawn_blocking(move || {
        load(GlobalMcpRegistrationContext {
            hook_runner: &hook_runner,
            data_directory: &data_directory,
            config_file: config_file.as_deref(),
            executable: executable.as_deref(),
        })
    })
    .await
    .unwrap_or_else(|_| Err(failed("configuration_read_failed")));
    validate(connection).await
}

async fn validate(
    connection: Result<Connection, GlobalMcpValidationOutcome>,
) -> GlobalMcpValidationOutcome {
    match connection {
        Ok(connection) => match transport::probe(connection).await {
            Ok(()) => GlobalMcpValidationOutcome::Connected,
            Err(reason) => failed(reason),
        },
        Err(outcome) => outcome,
    }
}

struct Connection {
    command: String,
    args: Vec<String>,
    env: BTreeMap<OsString, OsString>,
    inherit_env: bool,
    cwd: Option<PathBuf>,
    startup_timeout: Duration,
    tool_timeout: Duration,
}
fn failed(reason: &'static str) -> GlobalMcpValidationOutcome {
    GlobalMcpValidationOutcome::Failed { reason }
}
fn skipped(reason: &'static str) -> GlobalMcpValidationOutcome {
    GlobalMcpValidationOutcome::Skipped { reason }
}

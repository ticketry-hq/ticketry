//! Reading what a discovered tool's own command prints.
//!
//! Unlike the version probe, the command keeps the app's environment, because a
//! provider reads its sign-in and network settings from there. It never gets a
//! run's identity or credential.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::diagnostics::ToolHealth;
use super::probe::safe_probe_path;
use super::probe_output::{collect, CollectError, OutputLimits};
use super::supported_tools::SupportedTool;

const TOOL_OUTPUT_LIMITS: OutputLimits = OutputLimits {
    timeout: Duration::from_secs(20),
    max_bytes: 8 * 1024 * 1024,
};

/// Why a tool's command produced no usable output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolOutputError {
    /// Discovery found no executable it is willing to run.
    Unavailable,
    /// The command could not start, could not be read, or reported a failure.
    Failed,
    TimedOut,
}

/// Run a discovered tool with `args` and return what it wrote to stdout.
///
/// This blocks until the command exits or its deadline passes; an async caller
/// runs it on a blocking thread.
pub fn read_tool_output(tool: SupportedTool, args: &[&str]) -> Result<Vec<u8>, ToolOutputError> {
    let diagnostic = super::discover_tool(tool);
    match diagnostic.path {
        Some(path) if diagnostic.health == ToolHealth::Ready => {
            read_output(Path::new(&path), args, TOOL_OUTPUT_LIMITS)
        }
        _ => Err(ToolOutputError::Unavailable),
    }
}

pub(super) fn read_output(
    executable: &Path,
    args: &[&str],
    limits: OutputLimits,
) -> Result<Vec<u8>, ToolOutputError> {
    let mut command = Command::new(executable);
    command
        .args(args)
        // A neutral directory, so no project's configuration changes the answer.
        .current_dir(std::env::temp_dir())
        .env("PATH", safe_probe_path(executable))
        .env_remove("MUXED_AGENT_RUN_ID")
        .env_remove("TICKETRY_MCP_AUTHORIZATION")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = collect(&mut command, limits).map_err(|error| match error {
        CollectError::TimedOut => ToolOutputError::TimedOut,
        CollectError::NotStarted | CollectError::Unreadable => ToolOutputError::Failed,
    })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(ToolOutputError::Failed)
    }
}

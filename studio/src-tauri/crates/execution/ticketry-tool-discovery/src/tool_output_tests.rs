#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::probe_output::OutputLimits;
use super::tool_output::{read_output, ToolOutputError};

const LIMITS: OutputLimits = OutputLimits {
    timeout: Duration::from_secs(5),
    max_bytes: 1024 * 1024,
};

fn tool(root: &Path, script: &str) -> PathBuf {
    let path = root.join("codex");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn returns_only_stdout_for_the_given_arguments() {
    let root = tempfile::tempdir().unwrap();
    let path = tool(root.path(), "echo noise >&2; printf '%s|' \"$@\"");
    assert_eq!(
        read_output(&path, &["debug", "models"], LIMITS).unwrap(),
        b"debug|models|"
    );
}

#[test]
fn keeps_output_larger_than_a_version_probe_accepts() {
    let root = tempfile::tempdir().unwrap();
    let path = tool(root.path(), "/usr/bin/head -c 262144 /dev/zero");
    assert_eq!(read_output(&path, &[], LIMITS).unwrap().len(), 262_144);
}

#[test]
fn keeps_the_provider_environment_without_run_credentials() {
    // No other test in this crate reads these names.
    std::env::set_var("MUXED_AGENT_RUN_ID", "run");
    std::env::set_var("TICKETRY_MCP_AUTHORIZATION", "credential");
    let root = tempfile::tempdir().unwrap();
    let path = tool(
        root.path(),
        "printf '%s|%s|%s' \"$HOME\" \"${MUXED_AGENT_RUN_ID-unset}\" \"${TICKETRY_MCP_AUTHORIZATION-unset}\"",
    );
    assert_eq!(
        String::from_utf8(read_output(&path, &[], LIMITS).unwrap()).unwrap(),
        format!("{}|unset|unset", std::env::var("HOME").unwrap_or_default())
    );
}

#[test]
fn separates_a_failed_command_from_a_stalled_one() {
    let root = tempfile::tempdir().unwrap();
    let path = tool(root.path(), "echo partial; exit 3");
    assert_eq!(
        read_output(&path, &[], LIMITS),
        Err(ToolOutputError::Failed)
    );
    assert_eq!(
        read_output(&root.path().join("missing"), &[], LIMITS),
        Err(ToolOutputError::Failed)
    );
    let path = tool(root.path(), "exec /bin/sleep 10");
    let limits = OutputLimits {
        timeout: Duration::from_millis(200),
        ..LIMITS
    };
    assert_eq!(
        read_output(&path, &[], limits),
        Err(ToolOutputError::TimedOut)
    );
}

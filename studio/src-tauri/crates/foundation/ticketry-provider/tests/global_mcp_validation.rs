use std::{
    fs,
    path::{Path, PathBuf},
};
use ticketry_provider::{
    validate_claude_global_mcp, GlobalMcpRegistrationContext, GlobalMcpValidationOutcome,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mcp_probe.py")
}
fn context(config: &Path) -> GlobalMcpRegistrationContext<'_> {
    GlobalMcpRegistrationContext {
        hook_runner: Path::new("/ignored-hook"),
        data_directory: Path::new("/ignored-data"),
        config_file: Some(config),
        executable: Some(Path::new("/usr/bin/true")),
    }
}

#[tokio::test]
async fn claude_validates_the_configured_command_arguments_and_environment() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("claude.json");
    fs::write(&config, serde_json::to_vec(&serde_json::json!({"mcpServers":{"ticketry": {
        "type":"stdio", "command":"/usr/bin/python3", "args":[fixture(), "env", "configured-argument"], "env":{"TICKETRY_PROBE_TOKEN":"private-test-value"}
    }}})).unwrap()).unwrap();
    assert_eq!(
        validate_claude_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Connected
    );
}

#[tokio::test]
async fn codex_validates_configured_environment_forwarding_and_working_directory() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    std::env::set_var("TICKETRY_PROBE_FORWARDED", "forwarded-test-value");
    fs::write(
        &config,
        format!(
            r#"[mcp_servers.ticketry]
command = "/usr/bin/python3"
args = [{:?}, "codex", {:?}]
cwd = {:?}
env_vars = ["TICKETRY_PROBE_FORWARDED"]
enabled_tools = ["mcp_ping"]
disabled_tools = ["other_tool"]
startup_timeout_sec = 2.0
tool_timeout_sec = 2.0
[mcp_servers.ticketry.env]
TICKETRY_PROBE_TOKEN = "private-test-value"
"#,
            fixture().to_str().unwrap(),
            root.path().to_str().unwrap(),
            root.path().to_str().unwrap()
        ),
    )
    .unwrap();
    let result = ticketry_provider::validate_codex_global_mcp(context(&config)).await;
    std::env::remove_var("TICKETRY_PROBE_FORWARDED");
    assert_eq!(result, GlobalMcpValidationOutcome::Connected);
}

#[tokio::test]
async fn claude_expands_configuration_variables_before_connecting() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("claude.json");
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({"mcpServers":{"ticketry": {
            "command":"${TICKETRY_PROBE_MISSING_PYTHON:-/usr/bin/python3}",
            "args":[fixture(), "env", "${TICKETRY_PROBE_MISSING_ARG:-configured-argument}"],
            "env":{"TICKETRY_PROBE_TOKEN":"${TICKETRY_PROBE_MISSING_TOKEN:-private-test-value}"}
        }}}))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        validate_claude_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Connected
    );
}

fn claude_fixture(config: &Path, mode: &str) {
    fs::write(
        config,
        serde_json::to_vec(&serde_json::json!({"mcpServers":{"ticketry": {
            "command":"/usr/bin/python3", "args":[fixture(), mode]
        }}}))
        .unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn initialization_must_negotiate_a_supported_protocol() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("claude.json");
    claude_fixture(&config, "invalid-init");
    assert_eq!(
        validate_claude_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Failed {
            reason: "invalid_initialize_response"
        }
    );
}

#[tokio::test]
async fn oversized_provider_configuration_is_refused_before_parsing() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("claude.json");
    let mut contents = b"{}".to_vec();
    contents.resize(1024 * 1024 + 1, b' ');
    fs::write(&config, contents).unwrap();
    assert_eq!(
        validate_claude_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Failed {
            reason: "configuration_read_failed"
        }
    );
}

#[tokio::test]
async fn unknown_connection_settings_are_refused_instead_of_silently_ignored() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("claude.json");
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({"mcpServers":{"ticketry": {
            "command":"/usr/bin/python3", "args":[fixture(), "ok"], "cwd":root.path()
        }}}))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        validate_claude_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Failed {
            reason: "unsupported_connection"
        }
    );
}

#[tokio::test]
async fn broken_bridges_and_invalid_heartbeats_return_only_finite_diagnostics() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("claude.json");
    for (mode, reason) in [
        ("offline", "connection_closed"),
        ("invalid-response", "invalid_response"),
        ("wrong-server", "invalid_heartbeat_response"),
        ("oversized", "response_too_large"),
        ("tool-error", "heartbeat_failed"),
        ("rpc-error", "heartbeat_failed"),
    ] {
        claude_fixture(&config, mode);
        assert_eq!(
            validate_claude_global_mcp(context(&config)).await,
            GlobalMcpValidationOutcome::Failed { reason },
            "{mode}"
        );
    }
}

fn codex_fixture(config: &Path, mode: &str, extra_arg: &Path, settings: &str) {
    fs::write(config, format!("[mcp_servers.ticketry]\ncommand = \"/usr/bin/python3\"\nargs = [{:?}, {:?}, {:?}]\n{}\n", fixture().to_str().unwrap(), mode, extra_arg.to_str().unwrap(), settings)).unwrap();
}

#[tokio::test]
async fn disabled_servers_and_tool_policies_never_report_connected() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    for (settings, reason) in [
        ("enabled = false", "connection_disabled"),
        ("enabled_tools = [\"other\"]", "heartbeat_disallowed"),
        ("disabled_tools = [\"mcp_ping\"]", "heartbeat_disallowed"),
        ("startup_timeout_sec = -1", "invalid_configuration"),
        (
            "env_vars = [{name = \"REMOTE_SECRET\", source = \"remote\"}]",
            "unsupported_connection",
        ),
    ] {
        codex_fixture(&config, "ok", root.path(), settings);
        assert_eq!(
            ticketry_provider::validate_codex_global_mcp(context(&config)).await,
            GlobalMcpValidationOutcome::Failed { reason }
        );
    }
}

#[cfg(unix)]
async fn wait_for_probe_pids(path: &Path) -> Vec<i32> {
    for _ in 0..100 {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(pids) = serde_json::from_slice(&bytes) {
                return pids;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("probe fixture did not start");
}
#[cfg(unix)]
async fn assert_probe_processes_stopped(pids: &[i32]) {
    for _ in 0..100 {
        if pids.iter().all(|pid| unsafe { libc::kill(*pid, 0) } == -1) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("a probe process is still alive: {pids:?}");
}

#[tokio::test]
#[cfg(unix)]
async fn startup_timeout_terminates_and_reaps_the_probe_process_tree() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    let pids = root.path().join("probe-pids.json");
    codex_fixture(&config, "hang", &pids, "startup_timeout_sec = 0.25");
    assert_eq!(
        ticketry_provider::validate_codex_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Failed { reason: "timeout" }
    );
    assert_probe_processes_stopped(&wait_for_probe_pids(&pids).await).await;
}

#[tokio::test]
#[cfg(unix)]
async fn cancelling_a_check_terminates_and_reaps_the_probe_process_tree() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    let pids_file = root.path().join("probe-pids.json");
    codex_fixture(&config, "hang", &pids_file, "startup_timeout_sec = 10");
    let check = tokio::spawn(async move {
        ticketry_provider::validate_codex_global_mcp(context(&config)).await
    });
    let pids = wait_for_probe_pids(&pids_file).await;
    check.abort();
    assert!(check.await.unwrap_err().is_cancelled());
    assert_probe_processes_stopped(&pids).await;
}

#[tokio::test]
async fn codex_preserves_its_default_custom_certificate_environment() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    let before = std::env::var_os("SSL_CERT_FILE");
    std::env::set_var("SSL_CERT_FILE", "probe-test-certificate.pem");
    codex_fixture(&config, "ca", Path::new("probe-test-certificate.pem"), "");
    let result = ticketry_provider::validate_codex_global_mcp(context(&config)).await;
    match before {
        Some(value) => std::env::set_var("SSL_CERT_FILE", value),
        None => std::env::remove_var("SSL_CERT_FILE"),
    }
    assert_eq!(result, GlobalMcpValidationOutcome::Connected);
}

#[tokio::test]
async fn invalid_supported_codex_settings_do_not_report_connected() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    for settings in [
        "required = \"secret-invalid-value\"",
        "default_tools_approval_mode = \"secret-invalid-value\"",
        "[mcp_servers.ticketry.tools.mcp_ping]\noutput_token_limit = -1",
    ] {
        codex_fixture(&config, "ok", root.path(), settings);
        assert_eq!(
            ticketry_provider::validate_codex_global_mcp(context(&config)).await,
            GlobalMcpValidationOutcome::Failed {
                reason: "invalid_configuration"
            }
        );
    }
}

#[tokio::test]
async fn selected_profile_mcp_overrides_are_refused_instead_of_checking_the_base() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    for external in [false, true] {
        codex_fixture(&config, "ok", root.path(), "");
        let mut contents = format!(
            "profile = \"chosen\"\n{}",
            fs::read_to_string(&config).unwrap()
        );
        if external {
            fs::write(
                root.path().join("chosen.config.toml"),
                "[mcp_servers.ticketry]\nenabled = false\n",
            )
            .unwrap();
        } else {
            contents.push_str("[profiles.chosen.mcp_servers.ticketry]\nenabled = false\n");
        }
        fs::write(&config, contents).unwrap();
        assert_eq!(
            ticketry_provider::validate_codex_global_mcp(context(&config)).await,
            GlobalMcpValidationOutcome::Failed {
                reason: "unsupported_connection"
            }
        );
    }
}

#[tokio::test]
#[cfg(unix)]
async fn a_successful_check_also_terminates_and_reaps_the_probe_process_tree() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    let pids_file = root.path().join("probe-pids.json");
    codex_fixture(&config, "tree-ok", &pids_file, "");
    assert_eq!(
        ticketry_provider::validate_codex_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Connected
    );
    assert_probe_processes_stopped(&wait_for_probe_pids(&pids_file).await).await;
}

#[tokio::test]
async fn the_configured_tool_timeout_bounds_a_stalled_heartbeat() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    codex_fixture(&config, "tool-hang", root.path(), "tool_timeout_sec = 0.1");
    let started = std::time::Instant::now();
    assert_eq!(
        ticketry_provider::validate_codex_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Failed { reason: "timeout" }
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[tokio::test]
async fn absent_configuration_and_missing_provider_never_create_configuration() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    assert_eq!(
        ticketry_provider::validate_codex_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Skipped {
            reason: "configuration_missing"
        }
    );
    let mut absent = context(&config);
    absent.executable = Some(Path::new("/missing-provider-executable"));
    assert_eq!(
        ticketry_provider::validate_codex_global_mcp(absent).await,
        GlobalMcpValidationOutcome::Skipped {
            reason: "provider_not_installed"
        }
    );
    assert!(!config.exists());
}

#[tokio::test]
async fn a_standard_model_only_default_profile_uses_the_top_level_connection() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    codex_fixture(&config, "ok", root.path(), "");
    fs::write(
        &config,
        format!(
            "profile = \"chosen\"\n{}\n[profiles.chosen]\nmodel = \"configured-model\"\n",
            fs::read_to_string(&config).unwrap()
        ),
    )
    .unwrap();
    assert_eq!(
        ticketry_provider::validate_codex_global_mcp(context(&config)).await,
        GlobalMcpValidationOutcome::Connected
    );
}

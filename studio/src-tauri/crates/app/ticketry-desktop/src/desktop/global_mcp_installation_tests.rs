use super::installation::install_global_mcp_registration;
use super::tests::{assert_untouched, existing_provider_files, packaged_context};
use super::*;
use std::sync::mpsc;
use std::time::Duration;

#[tokio::test]
async fn explicit_setup_retries_partial_failure_after_startup_has_already_run() {
    let directory = tempfile::tempdir().unwrap();
    let context = packaged_context(directory.path());
    let lock = directory.path().join(".claude.json.lock");
    std::fs::create_dir(&lock).unwrap();
    let startup = GlobalMcpStartupRegistration::default();
    let (tx, rx) = mpsc::channel();
    startup.start(context.clone(), move |event| tx.send(event).unwrap());
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap().outcome,
        "failed"
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap().outcome,
        "registered"
    );

    let failed = install_global_mcp_registration(context.clone()).await;
    assert_eq!(
        serde_json::to_value(failed).unwrap(),
        serde_json::json!({
            "providers": [
                {"provider": "claude", "outcome": "failed", "reason": "locked", "connection": {"outcome": "skipped", "reason": "registration_refused"}},
                {"provider": "codex", "outcome": "unchanged", "reason": null, "connection": {"outcome": "failed", "reason": "spawn_failed"}}
            ]
        })
    );
    std::fs::remove_dir(lock).unwrap();
    let retry = install_global_mcp_registration(context).await;
    assert_eq!(
        serde_json::to_value(retry).unwrap(),
        serde_json::json!({
            "providers": [
                {"provider": "claude", "outcome": "registered", "reason": null, "connection": {"outcome": "failed", "reason": "spawn_failed"}},
                {"provider": "codex", "outcome": "unchanged", "reason": null, "connection": {"outcome": "failed", "reason": "spawn_failed"}}
            ]
        })
    );
}

#[tokio::test]
async fn explicit_setup_preserves_development_and_persisted_intent_exclusions() {
    for mode in 0..8 {
        let directory = tempfile::tempdir().unwrap();
        let mut context = packaged_context(directory.path());
        let (claude, codex) = existing_provider_files(&context);
        if mode == 0 {
            context.packaged_app = false;
        } else if mode == 1 {
            context.development_build = true;
        } else if mode < 6 {
            context.data_directory_overrides[mode - 2] = true;
        } else {
            context.setup_decision = if mode == 6 {
                None
            } else {
                Some(GlobalMcpSetupDecision::Skipped)
            };
        }
        let result = install_global_mcp_registration(context).await;
        let reason = if mode < 6 {
            "development_instance"
        } else {
            "setup_not_accepted"
        };
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({
                "providers": [
                    {"provider": "claude", "outcome": "skipped", "reason": reason, "connection": {"outcome": "skipped", "reason": reason}},
                    {"provider": "codex", "outcome": "skipped", "reason": reason, "connection": {"outcome": "skipped", "reason": reason}}
                ]
            })
        );
        assert_untouched(&claude, &codex);
    }
}

#[tokio::test]
async fn explicit_setup_reports_foreign_entries_without_replacing_provider_settings() {
    let directory = tempfile::tempdir().unwrap();
    let context = packaged_context(directory.path());
    let claude = context.claude_config_file.as_ref().unwrap();
    let codex = context.codex_config_file.as_ref().unwrap();
    let claude_contents =
        br#"{"theme":"dark","mcpServers":{"ticketry":{"command":"foreign-tool"}}}"#;
    let codex_contents =
        b"# keep comment\nmodel = 'model-1'\n[mcp_servers.ticketry]\ncommand = 'foreign-tool'\n";
    std::fs::write(claude, claude_contents).unwrap();
    std::fs::write(codex, codex_contents).unwrap();
    let result = install_global_mcp_registration(context.clone()).await;
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        serde_json::json!({
            "providers": [
                {"provider": "claude", "outcome": "skipped", "reason": "foreign_entry", "connection": {"outcome": "skipped", "reason": "registration_refused"}},
                {"provider": "codex", "outcome": "skipped", "reason": "foreign_entry", "connection": {"outcome": "skipped", "reason": "registration_refused"}}
            ]
        })
    );
    assert_eq!(std::fs::read(claude).unwrap(), claude_contents);
    assert_eq!(std::fs::read(codex).unwrap(), codex_contents);
}

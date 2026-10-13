use super::connections::check_global_mcp_connections;
use super::tests::packaged_context;
use super::{GlobalMcpStartupEvent, GlobalMcpStartupRegistration};

#[tokio::test]
async fn rerun_checks_the_configured_command_without_registering_or_rewriting_it() {
    let directory = tempfile::tempdir().unwrap();
    let context = packaged_context(directory.path());
    let claude = context.claude_config_file.as_ref().unwrap();
    let codex = context.codex_config_file.as_ref().unwrap();
    let claude_source = br#"{"mcpServers":{"ticketry":{"command":"/missing/configured-bridge","args":["configured-arg"]}}}"#;
    let codex_source = b"[mcp_servers.ticketry]\ncommand = '/missing/configured-bridge'\nargs = ['configured-arg']\n";
    std::fs::write(claude, claude_source).unwrap();
    std::fs::write(codex, codex_source).unwrap();

    let result = check_global_mcp_connections(context).await;

    assert_eq!(result.providers.len(), 2);
    for provider in result.providers {
        assert_eq!(provider.connection.unwrap().outcome, "failed");
    }
    assert_eq!(
        std::fs::read(directory.path().join(".claude.json")).unwrap(),
        claude_source
    );
    assert_eq!(
        std::fs::read(directory.path().join("config.toml")).unwrap(),
        codex_source
    );
}

#[test]
fn startup_reports_connection_checks_separately_without_waiting_for_the_probe() {
    let directory = tempfile::tempdir().unwrap();
    let context = packaged_context(directory.path());
    let (tx, rx) = std::sync::mpsc::channel();
    let began = std::time::Instant::now();
    GlobalMcpStartupRegistration::default().start_with_connection_report(
        context,
        |_| {},
        move |event| {
            let _ = tx.send(event);
        },
    );
    assert!(began.elapsed() < std::time::Duration::from_secs(1));
    let events: Vec<_> = (0..4)
        .map(|_| rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap())
        .collect();
    for (index, provider) in ["claude", "codex"].into_iter().enumerate() {
        assert_eq!(
            events[index],
            GlobalMcpStartupEvent {
                provider,
                outcome: "connection_checking",
                reason: None
            }
        );
        assert_eq!(
            events[index + 2],
            GlobalMcpStartupEvent {
                provider,
                outcome: "connection_failed",
                reason: Some("spawn_failed")
            }
        );
    }
}

#[tokio::test]
async fn connection_rerun_preserves_the_acceptance_and_development_gates() {
    for mode in 0..8 {
        let directory = tempfile::tempdir().unwrap();
        let mut context = packaged_context(directory.path());
        let (claude, codex) = super::tests::existing_provider_files(&context);
        match mode {
            0 => context.packaged_app = false,
            1 => context.development_build = true,
            2..=5 => context.data_directory_overrides[mode - 2] = true,
            6 => context.setup_decision = None,
            _ => context.setup_decision = Some(ticketry_settings::GlobalMcpSetupDecision::Skipped),
        }
        let result = check_global_mcp_connections(context).await;
        for provider in result.providers {
            assert_eq!(provider.connection.unwrap().outcome, "skipped");
        }
        super::tests::assert_untouched(&claude, &codex);
    }
}

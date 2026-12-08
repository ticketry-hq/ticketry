//! One host per slot, and a ticket authority built from the in-process MCP
//! runtime whose grants the listener accepts.

use super::*;
use ticketry_chat_host::SwitchPending;
use ticketry_data_directory::DataDirectoryGuard;

#[path = "../../../../../tests/common/mcp_database.rs"]
mod mcp_database;

#[tokio::test]
async fn the_slot_gets_one_host_and_reports_unready_until_the_sidecar_is() {
    let data = tempfile::tempdir().unwrap();
    let config = ChatHostConfig::new("/usr/bin/false".into(), 47397, data.path()).unwrap();
    let supervisor = ChatHostSupervisor::start(config);
    let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    let slot = ChatHostSlot::new();
    let watcher = install_chat_launches(&supervisor, &slot, database.clone(), None, SwitchPending::new()).unwrap();
    assert!(slot.host().is_some());
    assert!(!slot.is_ready());
    assert!(!slot.accepts_ticket_launches());
    assert!(install_chat_launches(&supervisor, &slot, database, None, SwitchPending::new()).is_none());
    watcher.shutdown().await;
    supervisor.shutdown().await;
}

/// The chat host issues through the authority it was given; a grant from
/// the MCP runtime's own authority authenticates at its socket, while one
/// from a startup placeholder does not.
#[tokio::test]
async fn a_grant_from_the_mcp_runtime_authority_authenticates_through_the_listener() {
    let directory = tempfile::Builder::new()
        .prefix("ticketry-grant-")
        .tempdir_in("/tmp")
        .unwrap();
    mcp_database::prepare_command_database(&directory).await;
    let guard = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let runtime =
        crate::desktop::mcp_runtime::start_in_process_mcp(directory.path(), &guard, None, None)
            .await
            .unwrap();
    let authority = TicketRunAuthority {
        run_authority: runtime.authority(),
        operations: ticketry_mcp::allowed_provider_operations(),
        hook_runner: "/opt/ticketry/ticketry-hook".into(),
        data_directory: directory.path().to_path_buf(),
    };
    let grant = authority
        .run_authority
        .issue("run-valid", authority.operations.clone())
        .await
        .unwrap();
    let mut client =
        ticketry_mcp::SocketClient::connect_run(runtime.socket_path(), "run-valid", &grant).await;
    let ping = client.call(1, "mcp_ping", serde_json::json!({})).await;
    assert!(ping["result"].is_object(), "{ping}");

    let database = sea_orm::Database::connect(format!(
        "sqlite:{}",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    let placeholder = ticketry_runs::RunAuthority::new(database)
        .issue("run-valid", authority.operations.clone())
        .await
        .unwrap();
    let (_refused, verdict) = ticketry_mcp::SocketClient::handshake(
        runtime.socket_path(),
        serde_json::json!({"ticketry_mcp_auth": 1, "mode": "run",
                           "agent_run_id": "run-valid", "authorization": placeholder}),
    )
    .await;
    assert_eq!(verdict["ok"], false, "{verdict}");
    runtime.shutdown().await;
}

/// Plan D13: on the user's own T3 server a run's tools are named
/// `mcp__tk<tag>r<n>__<tool>`; that stays within 64 characters for every
/// operation a ticket run may be granted, up to run 99999.
#[test]
fn attached_run_server_names_keep_every_granted_tool_within_64_characters() {
    let data = tempfile::tempdir().unwrap();
    let names = ticketry_chat_host::RunServerNames::attached_for(data.path());
    let server = names.name(99_999);
    assert_eq!(server.len(), 12, "tk + 4-character tag + r + 5 digits");
    let too_long: Vec<String> = ticketry_mcp::allowed_provider_operations()
        .into_iter()
        .map(|tool| format!("mcp__{server}__{tool}"))
        .filter(|name| name.len() > 64)
        .collect();
    assert!(too_long.is_empty(), "over 64 characters: {too_long:?}");
}

//! The launch service the desktop and the development adapter lend MCP
//! shares the composed chat host slot, so a host installed after startup is
//! the one `terminate_current_run` reaches.

use std::sync::Arc;

use tauri_graphql::TransportApiImpl;
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_launch::RunHost;

fn same_host(left: &Arc<dyn RunHost>, right: &Arc<dyn RunHost>) -> bool {
    std::ptr::eq(
        Arc::as_ptr(left) as *const (),
        Arc::as_ptr(right) as *const (),
    )
}

#[tokio::test]
async fn the_lent_launch_service_sees_the_host_installed_after_startup() {
    let directory = tempfile::tempdir().unwrap();
    ticketry_installation::provision(directory.path())
        .await
        .unwrap();
    let api = TransportApiImpl::new();
    let adopted = adopt_worktracker_and_install(
        &directory.path().join("rust-core.sqlite3"),
        directory.path(),
        &api,
        InstallationOwnership::Owned,
    )
    .await
    .expect("adopt and compose");
    let composed = adopted.runtime;

    let lent = composed.terminal_launch_service();
    assert!(lent.chat_host().host().is_none(), "no host before install");

    let installed: Arc<dyn RunHost> = Arc::new(ticketry_terminal::TerminalRunHost::new(
        composed.commands().clone(),
    ));
    composed.chat_host_slot().install(installed.clone());

    let seen = lent
        .chat_host()
        .host()
        .expect("the lent service sees the installed host");
    assert!(same_host(&seen, &installed));
    let clone_seen = lent.clone().chat_host().host().unwrap();
    assert!(same_host(&clone_seen, &installed));
}

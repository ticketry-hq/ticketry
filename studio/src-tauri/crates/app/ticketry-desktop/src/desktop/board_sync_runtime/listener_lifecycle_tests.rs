use std::{io::ErrorKind, net::Ipv4Addr, path::Path};

use tauri::{test::mock_app, AppHandle, Manager, Runtime};
use tauri_graphql::TransportApiImpl;
use ticketry_board_link::BOARD_LINK_PORTS;
use ticketry_chat_host::ChatHostStatus;
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{
    adopt_worktracker_and_install, ComposedCommandRuntime, InstallationOwnership,
};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, join_shared_board, leave_board, prepare_board_join_identity,
    prepare_board_join_offer, JoinBoardRequest,
};
use tokio::{sync::mpsc, time};

use super::{peer_health, start, stop, BoardTransport, DesktopServiceState, CHECK_INTERVAL};
use crate::{
    agent_chat::AgentChatState,
    desktop::{
        attached_chat_host::{start_attached_environment, stop_attached_environment},
        board_join_quiescence::DesktopJoinQuiescence,
        chat_host_startup::ChatHostStartInputs,
    },
};

// Reuse the tracer's fake sign-in and server; this case only needs one Mac's T3.
#[allow(dead_code)]
#[path = "../../../../../../tests/board_sync_tracer/t3_transport/fake_t3_code.rs"]
mod fake_t3_code;

struct ListenerBinds(mpsc::UnboundedSender<u16>);

pub(super) fn record_bind<R: Runtime>(app: &AppHandle<R>, transport: &BoardTransport) {
    if let Some(binds) = app.try_state::<ListenerBinds>() {
        binds.0.send(transport.listener.port().unwrap()).unwrap();
    }
}

#[tokio::test]
async fn leaving_closes_the_board_listener_and_rejoining_rebinds_it() {
    let local = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let (_local_guard, local_runtime) = open_board(local.path()).await;
    let (_source_guard, source_runtime) = open_board(source.path()).await;
    let database = local_runtime.commands();
    let old = activate_board_sharing(database, "Local Mac", BoardPersonChoice::new_person("Alex"))
        .await
        .unwrap();
    let owner = activate_board_sharing(
        source_runtime.commands(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();

    let t3 = fake_t3_code::FakeT3Code::start("listener-lifecycle").await;
    let environment = t3.environment_id();
    let link = format!(
        "http://127.0.0.1:{}/pair#token={}",
        t3.port(),
        t3.pairing_code()
    );
    let sign_in = ticketry_chat_host::connect(&link, |found| async move {
        assert_eq!(found, environment);
        Ok(())
    })
    .await
    .unwrap();
    sign_in.save(local.path()).unwrap();

    let app = mock_app();
    app.manage(DesktopServiceState::new());
    app.manage(AgentChatState::for_data_directory(local.path()));
    let (report_bind, mut binds) = mpsc::unbounded_channel();
    app.manage(ListenerBinds(report_bind));
    let state = app.state::<DesktopServiceState>();
    let inputs = ChatHostStartInputs {
        data_directory: local.path().to_owned(),
        database: database.clone(),
        ticket_authority: None,
        chat_host_slot: local_runtime.chat_host_slot(),
    };
    *state.chat_host_start.lock().unwrap() = Some(inputs.clone());
    start_attached_environment(
        app.handle(),
        &inputs,
        environment,
        sign_in.connection().connected_at,
    );
    let host = state.attached_hosts.lock().unwrap()[environment]
        .host
        .clone();
    let mut status = host.subscribe_status();
    time::timeout(
        CHECK_INTERVAL,
        status.wait_for(|status| *status == ChatHostStatus::Ready),
    )
    .await
    .expect("the fake T3 environment should become ready")
    .unwrap();

    start(
        app.handle(),
        local.path().to_owned(),
        database.clone(),
        local_runtime.documents().clone(),
        local_runtime.terminal_launch_service(),
        local_runtime.worktree_operations().cloned(),
    );
    let first = bound_port(&mut binds, "activation").await;

    assert!(leave_board(database).await.unwrap());
    wait_for("the listening port to close after leave", || {
        port_available(first).then_some(())
    })
    .await;
    wait_for("the runtime to observe sharing off", || {
        peer_health(&state).local_mac.is_none().then_some(())
    })
    .await;
    assert!(
        binds.try_recv().is_err(),
        "sharing off must leave the listener closed"
    );
    assert_eq!(host.status(), ChatHostStatus::Ready);

    let joining_mac_id = prepare_board_join_identity(database, &owner.mac_id)
        .await
        .unwrap();
    assert_ne!(joining_mac_id, old.mac_id);
    let offer =
        prepare_board_join_offer(source_runtime.commands(), &joining_mac_id, &joining_mac_id)
            .await
            .unwrap();
    let joined = join_shared_board(
        database,
        JoinBoardRequest {
            data_directory: local.path(),
            joining_mac_id: &joining_mac_id,
            authenticated_peer: &owner.mac_id,
            snapshot: &offer.snapshot,
            numbers: &offer.numbers,
            mac_name: "Local Mac",
            person: BoardPersonChoice::Existing(owner.person_id),
            accepts_remote_launches: None,
            pending_work: &DesktopJoinQuiescence,
        },
    )
    .await
    .unwrap();
    assert_eq!(joined.local_mac.mac_id, joining_mac_id);
    let rebound = bound_port(&mut binds, "rejoin").await;

    let handle = app.handle().clone();
    tokio::task::spawn_blocking(move || stop(&handle.state()))
        .await
        .unwrap();
    assert!(port_available(rebound));
    stop_attached_environment(&state, environment).await;
}

async fn open_board(directory: &Path) -> (DataDirectoryGuard, ComposedCommandRuntime) {
    let guard = DataDirectoryGuard::acquire(directory).unwrap();
    let board = adopt_worktracker_and_install(
        &directory.join("rust-core.sqlite3"),
        directory,
        &TransportApiImpl::new(),
        InstallationOwnership::Owned,
    )
    .await
    .unwrap();
    (guard, board.runtime)
}

async fn bound_port(binds: &mut mpsc::UnboundedReceiver<u16>, phase: &str) -> u16 {
    let port = time::timeout(CHECK_INTERVAL * 3, binds.recv())
        .await
        .unwrap_or_else(|_| panic!("the runtime did not bind after {phase}"))
        .unwrap();
    assert!(BOARD_LINK_PORTS.contains(&port));
    assert!(!port_available(port), "Board port {port} is not bound");
    port
}

// Probe the socket the runtime reported without connecting to another listener.
fn port_available(port: u16) -> bool {
    match std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::AddrInUse => false,
        Err(error) => panic!("could not probe Board port {port}: {error}"),
    }
}

async fn wait_for<T>(what: &str, mut observe: impl FnMut() -> Option<T>) -> T {
    time::timeout(CHECK_INTERVAL * 3, async {
        loop {
            if let Some(value) = observe() {
                return value;
            }
            time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

//! One sharing Mac with a ready fake T3 Code, for tests of the link runtime.

use std::{io::ErrorKind, net::Ipv4Addr, path::Path, sync::Arc};

use tauri::{
    test::{mock_app, MockRuntime},
    App, AppHandle, Manager, Runtime, State,
};
use tauri_graphql::TransportApiImpl;
use ticketry_board_link::BOARD_LINK_PORTS;
use ticketry_chat_host::{AttachedHost, ChatHostStatus};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{
    adopt_worktracker_and_install, ComposedCommandRuntime, InstallationOwnership,
};
use tokio::{sync::mpsc, time};

use super::{start, stop, BoardTransport, DesktopServiceState, CHECK_INTERVAL};
use crate::{
    agent_chat::AgentChatState,
    desktop::{
        attached_chat_host::{start_attached_environment, stop_attached_environment},
        chat_host_startup::ChatHostStartInputs,
    },
};

// Reuse the tracer's fake sign-in and server; these cases only need one Mac's T3.
#[allow(dead_code)]
#[path = "../../../../../../tests/board_sync_tracer/t3_transport/fake_t3_code.rs"]
mod fake_t3_code;

struct ListenerBinds(mpsc::UnboundedSender<u16>);

pub(super) fn record_bind<R: Runtime>(app: &AppHandle<R>, transport: &BoardTransport) {
    if let Some(binds) = app.try_state::<ListenerBinds>() {
        binds.0.send(transport.listener.port().unwrap()).unwrap();
    }
}

pub(super) struct SharingMac {
    pub(super) app: App<MockRuntime>,
    pub(super) binds: mpsc::UnboundedReceiver<u16>,
    pub(super) host: Arc<AttachedHost>,
    t3: fake_t3_code::FakeT3Code,
}

impl SharingMac {
    /// Sign in to a fake T3 Code and start the link runtime on this Board.
    pub(super) async fn start(
        directory: &Path,
        runtime: &ComposedCommandRuntime,
        name: &str,
    ) -> Self {
        Self::start_with(directory, runtime, name, |_| {}).await
    }

    /// As `start`, with more managed state for the runtime's test seams.
    pub(super) async fn start_with(
        directory: &Path,
        runtime: &ComposedCommandRuntime,
        name: &str,
        prepare: impl FnOnce(&App<MockRuntime>),
    ) -> Self {
        let t3 = fake_t3_code::FakeT3Code::start(name).await;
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
        sign_in.save(directory).unwrap();

        let app = mock_app();
        app.manage(DesktopServiceState::new());
        app.manage(AgentChatState::for_data_directory(directory));
        let (report_bind, binds) = mpsc::unbounded_channel();
        app.manage(ListenerBinds(report_bind));
        prepare(&app);
        let state = app.state::<DesktopServiceState>();
        let inputs = ChatHostStartInputs {
            data_directory: directory.to_owned(),
            database: runtime.commands().clone(),
            ticket_authority: None,
            chat_host_slot: runtime.chat_host_slot(),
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
            directory.to_owned(),
            runtime.commands().clone(),
            runtime.documents().clone(),
            runtime.terminal_launch_service(),
            runtime.worktree_operations().cloned(),
        );
        drop(state);
        Self {
            app,
            binds,
            host,
            t3,
        }
    }

    pub(super) fn state(&self) -> State<'_, DesktopServiceState> {
        self.app.state()
    }

    pub(super) async fn bound_port(&mut self, phase: &str) -> u16 {
        let port = time::timeout(CHECK_INTERVAL * 3, self.binds.recv())
            .await
            .unwrap_or_else(|_| panic!("the runtime did not bind after {phase}"))
            .unwrap();
        assert!(BOARD_LINK_PORTS.contains(&port));
        assert!(!port_available(port), "Board port {port} is not bound");
        port
    }

    pub(super) async fn stop(&self) {
        let handle = self.app.handle().clone();
        tokio::task::spawn_blocking(move || stop(&handle.state()))
            .await
            .unwrap();
        stop_attached_environment(&self.state(), self.t3.environment_id()).await;
    }
}

pub(super) async fn open_board(directory: &Path) -> (DataDirectoryGuard, ComposedCommandRuntime) {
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

// Probe the socket the runtime reported without connecting to another listener.
pub(super) fn port_available(port: u16) -> bool {
    match std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::AddrInUse => false,
        Err(error) => panic!("could not probe Board port {port}: {error}"),
    }
}

//! Process-owned Board links. Window lifecycle never owns these sockets.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use sea_orm::DatabaseConnection;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::DocumentsService;
use ticketry_runs::{RunsServices, StatusEventRepository};
use ticketry_workspace_runtime::WorktreeOperations;
use tokio::sync::watch;

use super::{
    board_peer_health::{project, roster, BoardPeerHealth},
    board_readiness::{selected_local_host, BOARD_MEMBERSHIP_CHANGED},
    board_transport::{is_sharing, BoardTransport},
    service_state::DesktopServiceState,
};

mod connections;
mod link_watchdog;
#[cfg(test)]
mod listener_lifecycle_tests;
mod one_link_per_peer;
#[cfg(test)]
mod sharing_mac_fixture;
#[cfg(test)]
mod stalled_link_tests;

use link_watchdog::LinkWatchdog;

const CHECK_INTERVAL: Duration = Duration::from_secs(5);

pub(crate) struct BoardSyncRuntime {
    stop: watch::Sender<bool>,
    task: tauri::async_runtime::JoinHandle<()>,
    health: Arc<Mutex<BoardPeerHealth>>,
}

pub(super) fn start<R: Runtime>(
    app: &AppHandle<R>,
    data_directory: PathBuf,
    database: DatabaseConnection,
    documents: DocumentsService,
    terminal_launch: ticketry_terminal::TerminalLaunchService,
    worktrees: Option<WorktreeOperations>,
) {
    let app = app.clone();
    let state = app.state::<DesktopServiceState>();
    let files = BoardBlobStore::new(&data_directory);
    let events = RunsServices::new(database.clone())
        .outbox()
        .events()
        .clone();
    let health = Arc::new(Mutex::new(BoardPeerHealth::default()));
    let backend = Arc::new(BoardSyncBackend {
        data_directory,
        database,
        documents,
        terminal_launch,
        worktrees,
        health: health.clone(),
        files,
        events,
    });
    let mut owner = state
        .board_sync_runtime
        .lock()
        .expect("Board sync lock poisoned");
    if owner.is_none() {
        let app = app.clone();
        let (stop, stopped) = watch::channel(false);
        let task = tauri::async_runtime::spawn(async move { run(app, backend, stopped).await });
        *owner = Some(BoardSyncRuntime { stop, task, health });
    }
}

pub(super) fn stop(state: &DesktopServiceState) {
    let task = state
        .board_sync_runtime
        .lock()
        .expect("Board sync lock poisoned")
        .take();
    if let Some(runtime) = task {
        runtime.stop.send_replace(true);
        let _ = tauri::async_runtime::block_on(runtime.task);
    }
}

struct BoardSyncBackend {
    data_directory: PathBuf,
    database: DatabaseConnection,
    documents: DocumentsService,
    terminal_launch: ticketry_terminal::TerminalLaunchService,
    worktrees: Option<WorktreeOperations>,
    health: Arc<Mutex<BoardPeerHealth>>,
    files: BoardBlobStore,
    events: StatusEventRepository,
}

async fn run<R: Runtime>(
    app: AppHandle<R>,
    backend: Arc<BoardSyncBackend>,
    mut stopped: watch::Receiver<bool>,
) {
    let mut current_mac = None;
    let watchdog = LinkWatchdog::new();
    while !*stopped.borrow() {
        let link = share(&app, &backend, &mut current_mac, &mut stopped, &watchdog);
        if let Err(step) = watchdog.watch(link).await {
            link_watchdog::record_stall(step);
            // The dropped link could not clear its peers, so the next one does.
            current_mac = None;
        }
        if *stopped.borrow() {
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(CHECK_INTERVAL) => {},
            _ = stopped.changed() => break,
        }
    }
}

/// Keep one Board link while this Mac shares a Board. Returns when sharing or
/// the selected T3 Code changes, or when there is nothing to share yet.
async fn share<R: Runtime>(
    app: &AppHandle<R>,
    backend: &Arc<BoardSyncBackend>,
    current_mac: &mut Option<String>,
    stopped: &mut watch::Receiver<bool>,
    watchdog: &LinkWatchdog,
) {
    let Ok(local) = ticketry_settings::local_board_actor(&backend.database).await else {
        return;
    };
    let Some(local) = local else {
        *current_mac = None;
        backend.publish(app, BoardPeerHealth::default());
        return;
    };
    if !is_sharing(&backend.database, &local.mac_id)
        .await
        .unwrap_or(false)
    {
        *current_mac = None;
        backend.publish(app, BoardPeerHealth::default());
        return;
    }
    if let Ok(peers) = roster(&backend.database, &backend.data_directory, &local.mac_id).await {
        if current_mac.as_deref() != Some(local.mac_id.as_str()) {
            // After a crash these durable rows can still say reachable.
            // Keep the advertised launch preference but clear reachability.
            for peer in &peers {
                if peer.launch.is_some_and(|launch| launch.reachable) {
                    backend.mark_unreachable(&peer.id).await;
                }
            }
            *current_mac = Some(local.mac_id.clone());
        }
        backend
            .publish_with_journal(
                app,
                project(&local.mac_id, &peers, None, |_| false, &HashMap::new()),
            )
            .await;
    }
    let Ok((host, environment)) = selected_local_host(app) else {
        return;
    };
    watchdog.enter("open the Board listener");
    if let Ok(transport) = BoardTransport::bind(host.clone(), environment.clone()).await {
        #[cfg(test)]
        sharing_mac_fixture::record_bind(app, &transport);
        connections::serve(
            app,
            backend.clone(),
            Arc::new(transport),
            &local.mac_id,
            &environment,
            &host,
            stopped,
            watchdog,
        )
        .await;
    }
}

pub(super) fn peer_health(state: &DesktopServiceState) -> BoardPeerHealth {
    state
        .board_sync_runtime
        .lock()
        .expect("Board sync lock poisoned")
        .as_ref()
        .map(|runtime| {
            runtime
                .health
                .lock()
                .expect("Board health lock poisoned")
                .clone()
        })
        .unwrap_or_default()
}

impl BoardSyncBackend {
    fn publish<R: Runtime>(&self, app: &AppHandle<R>, snapshot: BoardPeerHealth) {
        let mut current = self.health.lock().expect("Board health lock poisoned");
        if *current != snapshot {
            *current = snapshot;
            drop(current);
            let _ = app.emit(BOARD_MEMBERSHIP_CHANGED, ());
        }
    }

    /// Publish peer health together with the journal's join and history
    /// notices, so either kind of change refreshes the status readers.
    async fn publish_with_journal<R: Runtime>(&self, app: &AppHandle<R>, mut snapshot: BoardPeerHealth) {
        snapshot.journal = super::board_journal_notices::read(&self.database).await;
        self.publish(app, snapshot);
    }

    async fn mark_unreachable(&self, peer: &str) {
        let _ =
            ticketry_board_sync::mark_peer_unreachable(&self.database, &self.events, peer).await;
    }
}

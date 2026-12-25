//! Authenticated peer connections and the sync rounds they own.

use std::{collections::HashMap, sync::Arc, time::Duration};

use sea_orm::DbErr;
use tauri::{AppHandle, Manager, Runtime};
use ticketry_board_link::{AcceptedBoardLink, AuthenticatedBoardLink};
use tokio::{
    sync::watch,
    task::JoinSet,
    time::{sleep_until, Instant},
};

use super::{
    link_watchdog::{bounded, record_sync_end, LinkWatchdog, PENDING_LINK_LIMIT},
    one_link_per_peer::{self, ActiveLink},
    BoardSyncBackend, CHECK_INTERVAL,
};
use crate::desktop::{
    board_commands, board_introduction_refresh,
    board_io_deadline::BoardIoDeadline,
    board_join_session::serve_board_join,
    board_peer_health::{project, roster, unqualified, PeerFailure},
    board_readiness::selected_local_host,
    board_transport::{is_sharing, BoardIo, BoardTransport},
    service_state::DesktopServiceState,
};

const INTRODUCTION_CHECK_INTERVAL: Duration = Duration::from_secs(15);
const LINK_CHECK_INTERVAL: Duration = Duration::from_secs(30);
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(15);
const RETRY_AFTER_VERSION_MISMATCH: Duration = Duration::from_secs(30);
const MAX_PENDING_CONNECTIONS: usize = 16;

struct Candidate {
    peer: String,
    stream: Box<dyn BoardIo>,
    dialed: bool,
}

impl Candidate {
    fn new(link: AuthenticatedBoardLink<impl BoardIo + 'static>, dialed: bool) -> Self {
        let (peer, stream) = link.into_parts();
        Self {
            peer,
            stream: Box::new(stream),
            dialed,
        }
    }
}

pub(super) async fn serve<R: Runtime>(
    app: &AppHandle<R>,
    backend: Arc<BoardSyncBackend>,
    transport: Arc<BoardTransport>,
    local: &str,
    environment: &str,
    host: &Arc<ticketry_chat_host::AttachedHost>,
    stopped: &mut watch::Receiver<bool>,
    watchdog: &LinkWatchdog,
) {
    let mut check = tokio::time::interval(CHECK_INTERVAL);
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut pending = JoinSet::new();
    let mut syncing = JoinSet::new();
    let mut dialing = HashMap::new();
    let mut link_check = tokio::time::interval(LINK_CHECK_INTERVAL);
    link_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut link_facts = JoinSet::new();
    let mut linked = None;
    let mut failures = HashMap::new();
    let mut retry_after = HashMap::<String, Instant>::new();
    let mut accept_after = Instant::now();
    let mut active = HashMap::<String, ActiveLink>::new();
    let mut introductions = JoinSet::new();
    let mut introduction_pass = 0;
    let mut next_introduction_check = Instant::now();
    loop {
        watchdog.enter("wait for work");
        tokio::select! {
            _ = stopped.changed() => break,
            _ = check.tick() => {
                if !selected_local_host(app).is_ok_and(|(current, id)| &id == environment && Arc::ptr_eq(&current, host)) {
                    break;
                }
                #[cfg(test)]
                super::stalled_link_tests::stall_when_asked(app).await;
                watchdog.enter("read Board membership");
                match is_sharing(&backend.database, local).await {
                    Ok(true) => {},
                    Ok(false) => break,
                    Err(error) => {
                        eprintln!("Ticketry could not read Board membership: {error}");
                        continue;
                    }
                }
                watchdog.enter("read the Board Macs");
                let Ok(peers) = roster(&backend.database, &backend.data_directory, local).await else { continue };
                let Ok(departed) = ticketry_settings::departed_board_mac_ids(&backend.database).await else { continue };
                // An introduced Mac can prove its pair before its membership
                // row arrives in the first sync. Revocation remains decisive.
                let excluded = |id: &str| {
                    departed.iter().any(|departed_id| departed_id == id)
                        || peers.iter().any(|peer| peer.id == id && unqualified(peer, linked.as_deref()))
                };
                let interrupted: Vec<_> = active.keys().filter(|id| excluded(id)).cloned().collect();
                for id in interrupted {
                    if let Some(link) = active.remove(&id) {
                        link.abort();
                        watchdog.enter("mark a removed Mac unreachable");
                        backend.mark_unreachable(&id).await;
                    }
                }
                failures.retain(|id, _| peers.iter().any(|peer| &peer.id == id));
                let now = Instant::now();
                retry_after.retain(|_, until| *until > now);
                for peer in peers.iter().filter(|peer| active.contains_key(&peer.id)) {
                    // A sync stopped to protect deleted work fails again after
                    // the link is up, so it stays until the Mac is removed.
                    if peer.launch.is_some_and(|launch| launch.reachable)
                        && failures.get(&peer.id) != Some(&PeerFailure::Protected)
                    {
                        failures.remove(&peer.id);
                    }
                }
                watchdog.enter("publish Board health");
                backend.publish_with_journal(app, project(local, &peers, linked.clone(), |id| active.contains_key(id), &failures)).await;
                if introductions.is_empty() && now >= next_introduction_check {
                    let mut sponsors: Vec<_> = peers.iter()
                        .filter(|peer| active.contains_key(&peer.id) && !excluded(&peer.id))
                        .filter(|peer| peer.launch.is_some_and(|launch| launch.reachable))
                        .map(|peer| peer.id.as_str())
                        .collect();
                    let mut missing: Vec<_> = peers.iter()
                        .filter(|peer| peer.environment.is_none())
                        .map(|peer| peer.id.clone())
                        .collect();
                    sponsors.sort_unstable();
                    missing.sort_unstable();
                    if !sponsors.is_empty() && !missing.is_empty() {
                        let width = board_introduction_refresh::PAGE_SIZE;
                        let sponsor = sponsors[introduction_pass % sponsors.len()].to_owned();
                        let page = (introduction_pass / sponsors.len()) % missing.len().div_ceil(width);
                        let missing = missing.chunks(width).nth(page).expect("page in bounds").to_vec();
                        introduction_pass = introduction_pass.wrapping_add(1);
                        next_introduction_check = now + INTRODUCTION_CHECK_INTERVAL;
                        let host = host.clone();
                        let backend = backend.clone();
                        let local = local.to_owned();
                        let environment = environment.to_owned();
                        introductions.spawn(async move {
                            let _ = board_introduction_refresh::refresh(
                                &backend.database, &backend.data_directory, &local,
                                &environment, &host, &sponsor, missing,
                            ).await;
                        });
                    }
                }
                for peer in peers {
                    if pending.len() >= MAX_PENDING_CONNECTIONS { break; }
                    if active.contains_key(&peer.id) || dialing.values().any(|dial| dial == &peer.id)
                        || retry_after.contains_key(&peer.id) || peer.environment.is_none()
                        || unqualified(&peer, linked.as_deref())
                    {
                        continue;
                    }
                    let peer_id = peer.id.clone();
                    let transport = transport.clone();
                    let backend = backend.clone();
                    let local = local.to_owned();
                    let task = pending.spawn(bounded(PENDING_LINK_LIMIT, async move {
                        transport.reconnect(&backend.database, &backend.data_directory, &local, &peer.id).await
                            .map(|(peer, stream)| Some(Candidate { peer, stream, dialed: true }))
                    }));
                    dialing.insert(task.id(), peer_id);
                }
            }
            _ = introductions.join_next(), if !introductions.is_empty() => {}
            _ = link_check.tick(), if link_facts.is_empty() => {
                let host = host.clone();
                link_facts.spawn(async move { host.linked_peers().await });
            }
            Some(Ok(Ok(mut latest))) = link_facts.join_next(), if !link_facts.is_empty() => {
                latest.sort_by(|one, other| one.environment_id.cmp(&other.environment_id));
                linked = Some(latest);
            }
            accepted = async {
                sleep_until(accept_after).await;
                transport.listener.accept().await
            }, if pending.len() < MAX_PENDING_CONNECTIONS => {
                let admission = match accepted {
                    Ok(admission) => admission,
                    Err(error) => {
                        eprintln!("Ticketry could not accept a Board link: {error}");
                        accept_after = Instant::now() + CHECK_INTERVAL;
                        continue;
                    }
                };
                let backend = backend.clone();
                let transport = transport.clone();
                let local = local.to_owned();
                let host = host.clone();
                let environment = environment.to_owned();
                let still_attached = app.state::<DesktopServiceState>()
                    .attached_hosts.lock().expect("attached host lock poisoned")
                    .get(&environment)
                    .is_some_and(|runtime| Arc::ptr_eq(&runtime.host, &host));
                pending.spawn(bounded(PENDING_LINK_LIMIT, async move {
                    let stream = admission.admit().await?;
                    match transport.accept(stream, &backend.database, &backend.data_directory, &local).await? {
                        AcceptedBoardLink::Enrolled(link) => Ok(Some(Candidate::new(link, false))),
                        AcceptedBoardLink::Enrollment(link) => {
                            let _ = serve_board_join(&backend.database, &backend.data_directory, &local, &environment, link).await;
                            Ok(None)
                        }
                        AcceptedBoardLink::Commands(connection) => {
                            if !still_attached { return Ok(None) }
                            let _ = board_commands::serve(connection, board_commands::BoardCommandRuntime {
                                database: &backend.database,
                                data_directory: &backend.data_directory,
                                local_mac: &local,
                                terminal_launch: &backend.terminal_launch,
                                host: &host,
                                environment: &environment,
                                worktrees: backend.worktrees.as_ref(),
                            }).await;
                            Ok(None)
                        }
                        _ => Ok(None),
                    }
                }));
            }
            Some(entry) = pending.join_next_with_id(), if !pending.is_empty() => {
                match entry {
                    Ok((id, result)) => {
                        let dialed_peer = dialing.remove(&id);
                        match result {
                            Ok(Some(candidate)) => start_sync(local, &backend, &mut active, &mut syncing, candidate),
                            Err(error) => {
                                if let Some(peer) = dialed_peer.filter(|peer| !active.contains_key(peer)) {
                                    retry_after.insert(peer.clone(), Instant::now() + RETRY_AFTER_FAILURE);
                                    failures.insert(peer, PeerFailure::from_dial(&error));
                                }
                            }
                            Ok(None) => {}
                        }
                    }
                    Err(error) => {
                        if let Some(peer) = dialing.remove(&error.id()).filter(|peer| !active.contains_key(peer)) {
                            retry_after.insert(peer.clone(), Instant::now() + RETRY_AFTER_FAILURE);
                            failures.insert(peer, PeerFailure::Unreachable);
                        }
                    }
                }
            }
            Some(entry) = syncing.join_next_with_id(), if !syncing.is_empty() => {
                let (id, failure) = match entry {
                    Ok((id, Err(error))) => (id, PeerFailure::from_sync(error)),
                    Ok((id, Ok(()))) => (id, PeerFailure::Unreachable),
                    Err(error) => (error.id(), PeerFailure::Unreachable),
                };
                let peer = one_link_per_peer::ended(&active, id);
                if let Some(peer) = peer {
                    active.remove(&peer);
                    watchdog.enter("mark an ended link unreachable");
                    backend.mark_unreachable(&peer).await;
                    let wait = if matches!(&failure, PeerFailure::Version(_) | PeerFailure::Protected) {
                        RETRY_AFTER_VERSION_MISMATCH
                    } else {
                        CHECK_INTERVAL
                    };
                    retry_after.insert(peer.clone(), Instant::now() + wait);
                    failures.insert(peer, failure);
                }
            }
        }
    }
    watchdog.enter("close the Board link");
    introductions.shutdown().await;
    pending.shutdown().await;
    syncing.shutdown().await;
    link_facts.shutdown().await;
    for peer in active.keys() {
        backend.mark_unreachable(peer).await;
    }
    if let Ok(peers) = roster(&backend.database, &backend.data_directory, local).await {
        backend.publish(
            app,
            project(local, &peers, None, |_| false, &HashMap::new()),
        );
    }
}

fn start_sync(
    local: &str,
    backend: &Arc<BoardSyncBackend>,
    active: &mut HashMap<String, ActiveLink>,
    syncing: &mut JoinSet<Result<(), DbErr>>,
    candidate: Candidate,
) {
    let backend = backend.clone();
    let (peer, dialed) = (candidate.peer.clone(), candidate.dialed);
    let sync = async move {
        ticketry_workspace_runtime::run_board_workspace_link(
            &backend.database,
            &backend.events,
            &backend.documents,
            &backend.files,
            &candidate.peer,
            BoardIoDeadline::new(candidate.stream),
        )
        .await
        .inspect_err(|error| record_sync_end(&candidate.peer, &error.to_string()))
    };
    one_link_per_peer::keep(active, syncing, local, &peer, dialed, sync);
}

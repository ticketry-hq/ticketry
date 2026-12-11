//! Project the live Board link owner and the durable launch-consent receipt
//! into the desktop status read. Persistent reachability never proves a
//! connection on its own after a process restart.

use std::{collections::HashMap, io, path::Path};

use sea_orm::{DatabaseConnection, DbErr, EntityTrait};
use ticketry_board_link::EstablishedPair;
use ticketry_chat_host::{LinkedPeer, LinkedPeerError};
use ticketry_entities::BoardMacEntity;
use ticketry_runs::BoardPeerLaunchStatus;

use super::{
    board_introductions, board_journal_notices::BoardJournalNotices,
    board_readiness::BoardPeerStatus,
};

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct BoardPeerHealth {
    pub(super) local_mac: Option<String>,
    pub(super) statuses: HashMap<String, BoardPeerStatus>,
    pub(super) environments: HashMap<String, String>,
    pub(super) linked_peers: Option<Vec<LinkedPeer>>,
    /// Compared with the rest so a finished join or released history
    /// refreshes Settings and the footer like a peer change does.
    pub(super) journal: BoardJournalNotices,
}

pub(super) struct RosterPeer {
    pub(super) id: String,
    pub(super) environment: Option<String>,
    pub(super) launch: Option<BoardPeerLaunchStatus>,
}

pub(super) async fn roster(
    database: &DatabaseConnection,
    data_directory: &Path,
    local: &str,
) -> Result<Vec<RosterPeer>, DbErr> {
    let departed = ticketry_settings::departed_board_mac_ids(database).await?;
    let members = BoardMacEntity::find().all(database).await?;
    let mut peers = Vec::new();
    for peer in &members {
        if peer.id == local || departed.contains(&peer.id) {
            continue;
        }
        let environment = EstablishedPair::peer_environment(data_directory, local, &peer.id)
            .ok()
            .flatten()
            .or_else(|| {
                let offer =
                    board_introductions::pending(data_directory, local, &peer.id).ok()??;
                let issuer = &offer.issuer.mac_id;
                if departed.contains(issuer) || !members.iter().any(|member| &member.id == issuer) {
                    return None;
                }
                Some(offer.recipient.environment_id)
            });
        peers.push(RosterPeer {
            launch: ticketry_runs::board_peer_launch_status(database, &peer.id).await?,
            environment,
            id: peer.id.clone(),
        });
    }
    Ok(peers)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PeerFailure {
    Unreachable,
    Unqualified,
    Version(String),
    /// The peer sent a change that contradicts deleted work this Mac already
    /// reclaimed, so board-sync stopped the link rather than skip it.
    Protected,
}

/// The fail-stop refusal board-sync's journal retention authors.
pub(super) const PROTECTED_DELETED_WORK: &str = "Sync stopped to protect deleted work";

impl PeerFailure {
    pub(super) fn from_dial(error: &io::Error) -> Self {
        match error
            .get_ref()
            .and_then(|source| source.downcast_ref::<LinkedPeerError>())
        {
            Some(LinkedPeerError::FullAccessRequired) => Self::Unqualified,
            _ => Self::Unreachable,
        }
    }

    pub(super) fn from_sync(error: DbErr) -> Self {
        // The workspace and number-refill layers forward this DbErr unchanged.
        // Match only the two compatibility results authored by board-sync's
        // authenticated Hello check. Other database and I/O errors are outages.
        if let DbErr::Custom(message) = error {
            if message.starts_with(PROTECTED_DELETED_WORK) {
                return Self::Protected;
            }
            for prefix in [
                "sync paused: update Ticketry on ",
                "sync paused: Ticketry migrations differ on ",
            ] {
                if let Some(label) = message.strip_prefix(prefix).filter(|name| !name.is_empty()) {
                    return Self::Version(label.to_owned());
                }
            }
        }
        Self::Unreachable
    }
}

pub(super) fn unqualified(peer: &RosterPeer, linked: Option<&[LinkedPeer]>) -> bool {
    peer.environment
        .as_ref()
        .zip(linked)
        .is_some_and(|(environment, linked)| {
            !linked
                .iter()
                .any(|link| &link.environment_id == environment && link.access == "full-access")
        })
}

pub(super) fn project(
    local: &str,
    peers: &[RosterPeer],
    linked: Option<Vec<LinkedPeer>>,
    active: impl Fn(&str) -> bool,
    failures: &HashMap<String, PeerFailure>,
) -> BoardPeerHealth {
    let mut snapshot = BoardPeerHealth {
        local_mac: Some(local.to_owned()),
        linked_peers: linked,
        ..BoardPeerHealth::default()
    };
    for peer in peers {
        if let Some(environment) = &peer.environment {
            snapshot
                .environments
                .insert(peer.id.clone(), environment.clone());
        }
        let accepts_remote_launches = peer
            .launch
            .and_then(|launch| launch.accepts_remote_launches);
        let status = if unqualified(peer, snapshot.linked_peers.as_deref()) {
            BoardPeerStatus::Unqualified
        } else if failures.get(&peer.id) == Some(&PeerFailure::Protected) {
            // Its next round would be refused again; only removal clears it.
            BoardPeerStatus::Protected
        } else if active(&peer.id) && peer.launch.is_some_and(|launch| launch.reachable) {
            BoardPeerStatus::InStep {
                accepts_remote_launches,
            }
        } else {
            match failures.get(&peer.id) {
                Some(PeerFailure::Version(name)) => BoardPeerStatus::Version {
                    update_mac_name: name.clone(),
                },
                Some(PeerFailure::Unqualified) => BoardPeerStatus::Unqualified,
                Some(PeerFailure::Protected) => BoardPeerStatus::Protected,
                _ => BoardPeerStatus::Unreachable {
                    accepts_remote_launches,
                },
            }
        };
        snapshot.statuses.insert(peer.id.clone(), status);
    }
    snapshot
}

#[cfg(test)]
#[path = "board_peer_health_tests.rs"]
mod tests;

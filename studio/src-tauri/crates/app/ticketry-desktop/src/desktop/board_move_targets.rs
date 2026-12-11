//! Read-only readiness for Move here and Send to.

use sea_orm::{DatabaseConnection, EntityTrait};
use tauri::{Manager, Runtime, Webview};
use ticketry_entities::{
    BoardMacEntity, BoardModuleFolderPresenceEntity, BoardModuleFolderPresenceModel,
};
use uuid::Uuid;

use super::super::{MoveAvailability, MoveRepository, MoveTarget};
use super::{display, MoveSession, SourceRun};
use crate::desktop::{
    board_readiness::BoardPeerStatus, board_sync_runtime::peer_health,
    launch_runtime::DesktopLaunchRuntime, service_state::DesktopServiceState,
};

impl MoveSession<'_> {
    async fn module_presence(
        &self,
        mac: &str,
        module: &str,
    ) -> Result<Option<BoardModuleFolderPresenceModel>, String> {
        module_presence(self.database, mac, module).await
    }
}

async fn module_presence(
    database: &DatabaseConnection,
    mac: &str,
    module: &str,
) -> Result<Option<BoardModuleFolderPresenceModel>, String> {
    let module = Uuid::parse_str(module)
        .map_err(display)?
        .simple()
        .to_string();
    BoardModuleFolderPresenceEntity::find_by_id((mac.to_owned(), module))
        .one(database)
        .await
        .map_err(display)
}

/// A Board Mac that "Send to" may offer for a Module.
#[derive(Debug, PartialEq, Eq)]
struct SendToCandidate {
    mac_id: String,
    name: String,
}

/// Other active Board Macs that have this Module's folder and accept launches
/// from other machines. Live reachability is judged afterwards by the caller.
async fn send_to_candidates(
    database: &DatabaseConnection,
    local_mac_id: &str,
    module: &str,
) -> Result<Vec<SendToCandidate>, String> {
    let departed = ticketry_settings::departed_board_mac_ids(database)
        .await
        .map_err(display)?;
    let mut candidates = Vec::new();
    for peer in BoardMacEntity::find()
        .all(database)
        .await
        .map_err(display)?
    {
        if peer.id == local_mac_id || departed.contains(&peer.id) {
            continue;
        }
        if !module_presence(database, &peer.id, module)
            .await?
            .is_some_and(|row| row.available)
            || !ticketry_runs::board_peer_launch_status(database, &peer.id)
                .await
                .map_err(display)?
                .is_some_and(|status| status.accepts_remote_launches == Some(true))
        {
            continue;
        }
        candidates.push(SendToCandidate {
            mac_id: peer.id,
            name: peer.name,
        });
    }
    Ok(candidates)
}

pub(in crate::desktop::board_move_command) async fn targets<R: Runtime>(
    webview: &Webview<R>,
    launch: &DesktopLaunchRuntime,
    run_id: &str,
) -> Result<Vec<MoveTarget>, String> {
    let Some(session) = MoveSession::read(webview, launch).await? else {
        return Ok(Vec::new());
    };
    let Some(source) = session
        .source(run_id)
        .await?
        .filter(|source| !source.inactive)
    else {
        return Ok(Vec::new());
    };
    let module = source
        .ticket
        .module_id
        .as_deref()
        .expect("resolved ticket has a Module");
    let health = peer_health(&webview.state::<DesktopServiceState>());
    if source.mac_id != session.local.mac_id {
        let mut availability = if !matches!(
            health.statuses.get(&source.mac_id),
            Some(BoardPeerStatus::InStep { .. })
        ) {
            unavailable("The source Mac is unreachable.")
        } else if ticketry_work_management::usable_folder(session.database, module)
            .await
            .is_ok()
        {
            MoveAvailability::Ready
        } else if let Some(address) = session
            .module_presence(&source.mac_id, module)
            .await?
            .filter(|row| row.available)
            .and_then(|row| row.repository_address)
            .and_then(|address| ticketry_board_sync::board_repository_address(&address))
        {
            MoveAvailability::NeedsFolder {
                repository: MoveRepository {
                    source_mac_id: source.mac_id.clone(),
                    repository_address: address,
                },
            }
        } else {
            unavailable("The source Mac has no usable Git remote for this Module.")
        };
        if !matches!(availability, MoveAvailability::Unavailable { .. }) {
            availability =
                check_target(&session, &source, &session.local.mac_id, availability).await?;
        }
        return Ok(vec![MoveTarget {
            mac_id: session.local.mac_id.clone(),
            name: session.local.mac_name.clone(),
            here: true,
            availability,
        }]);
    }

    let mut targets = Vec::new();
    let mut source_checked = None;
    for peer in send_to_candidates(session.database, &session.local.mac_id, module).await? {
        if let Some(availability) = peer_unavailable(health.statuses.get(&peer.mac_id)) {
            targets.push(MoveTarget {
                mac_id: peer.mac_id,
                name: peer.name,
                here: false,
                availability,
            });
            continue;
        }
        if source_checked.is_none() {
            source_checked =
                Some(check_target(&session, &source, &peer.mac_id, MoveAvailability::Ready).await?);
        }
        let availability = match source_checked.as_ref() {
            Some(MoveAvailability::Unavailable { reason }) => unavailable(reason.clone()),
            _ => MoveAvailability::Ready,
        };
        targets.push(MoveTarget {
            mac_id: peer.mac_id,
            name: peer.name,
            here: false,
            availability,
        });
    }
    targets.sort_by(|left, right| (&left.name, &left.mac_id).cmp(&(&right.name, &right.mac_id)));
    Ok(targets)
}

fn peer_unavailable(status: Option<&BoardPeerStatus>) -> Option<MoveAvailability> {
    match status {
        Some(BoardPeerStatus::InStep {
            accepts_remote_launches: Some(true),
        }) => None,
        Some(BoardPeerStatus::InStep { .. }) => Some(unavailable(
            "This Mac has not confirmed that it accepts launches.",
        )),
        Some(BoardPeerStatus::Version { update_mac_name }) => Some(unavailable(format!(
            "Update Ticketry on {update_mac_name} to move this chat."
        ))),
        Some(BoardPeerStatus::Unqualified) => {
            Some(unavailable("This Mac needs a Full access T3 Code link."))
        }
        _ => Some(unavailable("This Mac is unreachable.")),
    }
}

async fn check_target(
    session: &MoveSession<'_>,
    source: &SourceRun,
    destination: &str,
    available: MoveAvailability,
) -> Result<MoveAvailability, String> {
    let Some(permit) = session.permit(Uuid::new_v4(), source, destination).await? else {
        return Ok(unavailable("The Board link for Move is unavailable."));
    };
    Ok(match session.check_source(permit).await {
        Ok(()) => available,
        Err(error) => unavailable(error.to_string()),
    })
}

fn unavailable(reason: impl Into<String>) -> MoveAvailability {
    MoveAvailability::Unavailable {
        reason: reason.into(),
    }
}

#[cfg(test)]
#[path = "board_move_targets_tests.rs"]
mod tests;

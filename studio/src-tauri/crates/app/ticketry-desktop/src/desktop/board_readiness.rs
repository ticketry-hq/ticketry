//! Read Board membership and verify the selected local T3 Code prerequisites.

use std::collections::HashMap;

use serde::Serialize;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use tauri::Manager;
use tauri::{Runtime, State, Webview};

use super::{launch_runtime::DesktopLaunchRuntime, main_webview::require_main_webview};

pub(super) const BOARD_MEMBERSHIP_CHANGED: &str = "desktop-board-membership-changed";

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(super) use attached::{local_facts_support_activation, selected_local_host};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BoardSharingStatus {
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_mac_id: Option<String>,
    needs_fresh_enrollment: bool,
    departed_mac_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    leave_number_return: Option<&'static str>,
    readiness: BoardReadiness,
    peers: HashMap<String, BoardPeerStatus>,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    journal: super::board_journal_notices::BoardJournalNotices,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub(super) enum BoardPeerStatus {
    InStep {
        #[serde(skip_serializing_if = "Option::is_none")]
        accepts_remote_launches: Option<bool>,
    },
    Unreachable {
        #[serde(skip_serializing_if = "Option::is_none")]
        accepts_remote_launches: Option<bool>,
    },
    Version {
        update_mac_name: String,
    },
    Unqualified,
    /// Sync with this Mac stopped to protect deleted work.
    Protected,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum BoardReadiness {
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    Unsupported,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    Unavailable,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    NotMyT3Code,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    Available {
        activation_ready: bool,
        local_missing: Vec<&'static str>,
        macs: Vec<LinkedMac>,
    },
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkedMac {
    link_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    board_mac_id: Option<String>,
    name: String,
    missing: Vec<&'static str>,
    board: &'static str,
    /// Whether that Mac reported its link back to this Mac and its Preview
    /// tunnel switch over the Board command link.
    checked_on_mac: bool,
}

#[tauri::command]
pub(crate) async fn desktop_board_sharing_status<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    include_readiness: Option<bool>,
) -> Result<BoardSharingStatus, String> {
    require_main_webview(
        &webview,
        "Board status is restricted to Ticketry’s main web view",
    )?;
    let database = launch.commands()?;
    let departed_mac_ids = ticketry_settings::departed_board_mac_ids(database)
        .await
        .map_err(|error| error.to_string())?;
    let known_local_mac_id = ticketry_settings::local_board_actor(database)
        .await
        .map_err(|error| error.to_string())?
        .map(|actor| actor.mac_id);
    let needs_fresh_enrollment = known_local_mac_id
        .as_ref()
        .is_some_and(|id| departed_mac_ids.contains(id));
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    let leave_number_return = match known_local_mac_id
        .as_deref()
        .filter(|_| needs_fresh_enrollment)
    {
        Some(id) => super::board_leave::number_return_status(database, id)
            .await
            .map_err(|error| error.to_string())?,
        None => None,
    };
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    let leave_number_return = None;
    let local_mac_id = known_local_mac_id.filter(|_| !needs_fresh_enrollment);
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    let (readiness, peers) = attached::status(
        webview.app_handle(),
        database,
        local_mac_id.as_deref(),
        &departed_mac_ids,
        include_readiness.unwrap_or(false),
    )
    .await
    .map_err(|error| error.to_string())?;
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    let (readiness, peers) = {
        let _ = include_readiness;
        (BoardReadiness::Unsupported, HashMap::new())
    };
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    let journal = super::board_journal_notices::read(database).await;
    Ok(BoardSharingStatus {
        #[cfg(all(target_os = "macos", feature = "agent-chat"))]
        journal,
        enabled: local_mac_id.is_some(),
        local_mac_id,
        needs_fresh_enrollment,
        departed_mac_ids,
        leave_number_return,
        readiness,
        peers,
    })
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod attached {
    use std::{collections::HashMap, sync::Arc};

    use sea_orm::{DatabaseConnection, DbErr};

    use tauri::{AppHandle, Manager, Runtime};
    use ticketry_chat_host::{
        AttachedHost, ChatEndpoint, LinkedPeer, LinkedPeerReadiness, ServerMode,
    };

    use super::{BoardPeerStatus, BoardReadiness, LinkedMac};
    use crate::desktop::{
        board_peer_health::{project, roster, BoardPeerHealth},
        board_peer_link_view::{ask, PeerReport},
        board_sync_runtime::peer_health,
        chat_server_choice::server_scene,
        data_directory::DesktopDataDirectoryOwnership,
        service_state::DesktopServiceState,
    };

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(in crate::desktop) enum LocalHostUnavailable {
        NotMyT3Code,
        Unavailable,
    }

    pub(super) async fn status<R: Runtime>(
        app: &AppHandle<R>,
        database: &DatabaseConnection,
        local_mac: Option<&str>,
        departed: &[String],
        include_readiness: bool,
    ) -> Result<(BoardReadiness, HashMap<String, BoardPeerStatus>), DbErr> {
        let mut health = BoardPeerHealth::default();
        if let Some(local) = local_mac {
            health = peer_health(&app.state::<DesktopServiceState>());
            if health.local_mac.as_deref() != Some(local) {
                let directory = app.state::<DesktopDataDirectoryOwnership>();
                let peers = roster(database, &directory.data_directory, local).await?;
                health = project(local, &peers, None, |_| false, &HashMap::new());
            }
            health.statuses.retain(|peer, _| !departed.contains(peer));
        }
        let readiness = if include_readiness {
            read(app, &health).await
        } else if let Some(linked) = health.linked_peers.clone() {
            from_linked_peers(None, linked, &health, &HashMap::new())
        } else {
            BoardReadiness::Unavailable
        };
        Ok((readiness, health.statuses))
    }

    async fn read<R: Runtime>(app: &AppHandle<R>, health: &BoardPeerHealth) -> BoardReadiness {
        let state = app.state::<DesktopServiceState>();
        // Keep a concurrent reconnect from replacing this verified loopback
        // connection with a different origin during the local reads.
        let Ok(device_edit) = state.chat_device_edit.try_lock() else {
            return BoardReadiness::Unavailable;
        };
        let (host, environment) = match selected_local_host(app) {
            Ok(selected) => selected,
            Err(LocalHostUnavailable::NotMyT3Code) => return BoardReadiness::NotMyT3Code,
            Err(LocalHostUnavailable::Unavailable) => return BoardReadiness::Unavailable,
        };
        let (local, peers) =
            match futures_util::future::try_join(host.linked_peer_readiness(), host.linked_peers())
                .await
            {
                Ok(read) => read,
                Err(_) => return BoardReadiness::Unavailable,
            };
        // Asking other Macs is an ordinary Board command dial, like launch
        // and Move, so it does not hold up chat-device edits.
        drop(device_edit);
        let reports = ask_members(app, &host, &environment, &peers, health).await;
        from_linked_peers(Some(local), peers, health, &reports)
    }

    /// Ask every reachable Board member among the linked Macs at once.
    async fn ask_members<R: Runtime>(
        app: &AppHandle<R>,
        host: &AttachedHost,
        environment: &str,
        peers: &[LinkedPeer],
        health: &BoardPeerHealth,
    ) -> HashMap<String, PeerReport> {
        let Some(local_mac) = health.local_mac.as_deref() else {
            return HashMap::new();
        };
        let directory = app.state::<DesktopDataDirectoryOwnership>();
        let asks = peers.iter().filter_map(|peer| {
            let (mac, status) = member(&peer.environment_id, health)?;
            let reachable = matches!(
                status,
                BoardPeerStatus::InStep { .. } | BoardPeerStatus::Version { .. }
            );
            reachable.then(|| async {
                let report =
                    ask(host, environment, &directory.data_directory, local_mac, mac).await;
                (peer.environment_id.clone(), report)
            })
        });
        futures_util::future::join_all(asks)
            .await
            .into_iter()
            .collect()
    }

    /// The single Board member enrolled with this T3 environment.
    fn member<'a>(
        environment: &str,
        health: &'a BoardPeerHealth,
    ) -> Option<(&'a String, &'a BoardPeerStatus)> {
        let mut matches = health.environments.iter().filter_map(|(id, linked)| {
            (linked == environment)
                .then(|| health.statuses.get(id).map(|status| (id, status)))
                .flatten()
        });
        matches.next().filter(|_| matches.next().is_none())
    }

    pub(in crate::desktop) fn selected_local_host<R: Runtime>(
        app: &AppHandle<R>,
    ) -> Result<(Arc<AttachedHost>, String), LocalHostUnavailable> {
        use LocalHostUnavailable::{NotMyT3Code, Unavailable};

        let scene = server_scene(app).ok_or(Unavailable)?;
        let (_, default) = scene.default_chat_device();
        if default.mode != ServerMode::Attached {
            return Err(NotMyT3Code);
        }
        let environment = default.environment_id.ok_or(Unavailable)?;
        let host = scene
            .attached
            .get(&environment)
            .cloned()
            .ok_or(Unavailable)?;
        let endpoint = host.endpoint().ok_or(Unavailable)?;
        if endpoint.loopback_http_port().is_none() || endpoint.environment_id() != environment {
            return Err(NotMyT3Code);
        }
        Ok((host, environment))
    }

    fn from_linked_peers(
        local: Option<LinkedPeerReadiness>,
        peers: Vec<LinkedPeer>,
        health: &BoardPeerHealth,
        reports: &HashMap<String, PeerReport>,
    ) -> BoardReadiness {
        let mut local_missing = Vec::new();
        let mut activation_ready = false;
        if let Some(local) = local {
            if local.linked_environments_enabled == Some(false) {
                local_missing.push("linked-environments");
            }
            if local.preview_tunnel_enabled == Some(false) {
                local_missing.push("preview-tunnel");
            }
            if local.session_has_access_write == Some(false)
                || local.session_has_terminal_operate == Some(false)
            {
                local_missing.push("pairing-permissions");
            }
            activation_ready = local_facts_support_activation(local);
        }
        BoardReadiness::Available {
            activation_ready,
            local_missing,
            macs: peers
                .into_iter()
                .map(|peer| {
                    let member = member(&peer.environment_id, health);
                    let board = match member.map(|(_, status)| status) {
                        Some(BoardPeerStatus::InStep { .. }) => "reachable",
                        Some(BoardPeerStatus::Unreachable { .. }) => "unreachable",
                        Some(BoardPeerStatus::Version { .. }) => "reachable",
                        _ => "unchecked",
                    };
                    let mut missing = if peer.access == "full-access" {
                        vec![]
                    } else {
                        vec!["outbound-full-access"]
                    };
                    let (reported, checked_on_mac) = reports
                        .get(&peer.environment_id)
                        .unwrap_or(&PeerReport::NotChecked)
                        .missing();
                    missing.extend(reported);
                    LinkedMac {
                        link_id: peer.environment_id,
                        board_mac_id: member.map(|(id, _)| id.clone()),
                        name: peer.label,
                        missing,
                        board,
                        checked_on_mac,
                    }
                })
                .collect(),
        }
    }

    pub(in crate::desktop) fn local_facts_support_activation(local: LinkedPeerReadiness) -> bool {
        local.linked_environments_enabled == Some(true)
            && local.session_has_access_write == Some(true)
            && local.session_has_terminal_operate == Some(true)
    }

    #[cfg(test)]
    #[path = "readiness_tests.rs"]
    mod tests;
}

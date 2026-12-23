//! What each Board Mac can start an agent with: its accounts and models as
//! its own T3 Code lists them. The start box shows this Mac's list and asks
//! the others for theirs; a Mac that does not answer is shown as such.

use std::{collections::HashMap, path::Path, sync::Arc, time::Duration};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use ticketry_chat_host::{AttachedHost, LaunchAccountOptions};
use ticketry_settings::FavoriteModel;

use super::board_commands::{BoardCommand, BoardCommandOutcome};

/// The start box waits this long for one Mac before showing it as not
/// reachable.
const ASK_TIMEOUT: Duration = Duration::from_secs(10);

/// One Mac's own answer.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MacOffer {
    pub(super) accounts: Vec<LaunchAccountOptions>,
    /// Whether that Mac lets the other Board Macs start agents on it.
    pub(super) accepts_launches: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MacLaunchOptions {
    /// Absent on a Mac that shares no Board.
    pub(super) mac_id: Option<String>,
    pub(super) name: String,
    pub(super) is_local: bool,
    pub(super) reachable: bool,
    #[serde(flatten)]
    pub(super) offer: MacOffer,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LaunchOptions {
    pub(super) macs: Vec<MacLaunchOptions>,
    /// Starred in T3 Code; Ticketry's own stars replace them once set.
    pub(super) favorites: Vec<FavoriteModel>,
}

/// This Mac's offer, for its own start box or an asking peer.
pub(super) async fn local_offer(
    database: &DatabaseConnection,
    host: &AttachedHost,
) -> Option<(MacOffer, Vec<FavoriteModel>)> {
    let (accounts, favorites) = host.local_launch_options().await.ok()?;
    let accepts_launches = ticketry_settings::require_remote_launch_consent(database)
        .await
        .is_ok();
    let favorites = favorites
        .into_iter()
        .map(|(provider, model)| FavoriteModel { provider, model })
        .collect();
    Some((
        MacOffer {
            accounts,
            accepts_launches,
        },
        favorites,
    ))
}

/// Another Mac's offer over the Board command link; `None` when it did not
/// answer.
pub(super) async fn ask(
    host: &AttachedHost,
    environment: &str,
    data_directory: &Path,
    local_mac: &str,
    peer: &str,
) -> Option<MacOffer> {
    let asked = async {
        super::board_transport::dial_command(host, environment, data_directory, local_mac, peer)
            .await?
            .request::<_, BoardCommandOutcome>(&BoardCommand::ReadLaunchOptions)
            .await
    };
    match tokio::time::timeout(ASK_TIMEOUT, asked).await {
        Ok(Ok(BoardCommandOutcome::LaunchOptions(offer))) => Some(offer),
        _ => None,
    }
}

/// Every Board Mac's options, this Mac first.
pub(super) async fn read(
    database: &DatabaseConnection,
    data_directory: &Path,
    selected: Option<(Arc<AttachedHost>, String)>,
) -> Result<LaunchOptions, String> {
    let actor = ticketry_settings::local_board_actor(database)
        .await
        .map_err(|error| error.to_string())?;
    let sharing = match actor.as_ref() {
        Some(actor) => !ticketry_settings::has_departed(database, &actor.mac_id)
            .await
            .map_err(|error| error.to_string())?,
        None => false,
    };
    let local = async {
        match selected.as_ref() {
            Some((host, _)) => local_offer(database, host).await,
            None => None,
        }
    };
    let others = async {
        match actor.as_ref().filter(|_| sharing) {
            Some(actor) => {
                other_macs(database, data_directory, selected.as_ref(), &actor.mac_id).await
            }
            None => Ok(Vec::new()),
        }
    };
    let (local, others) = futures_util::future::join(local, others).await;
    let reachable = local.is_some();
    let (offer, favorites) = local.unwrap_or_default();
    let mut macs = vec![MacLaunchOptions {
        mac_id: actor
            .as_ref()
            .filter(|_| sharing)
            .map(|actor| actor.mac_id.clone()),
        name: actor.map_or_else(|| "This Mac".to_owned(), |actor| actor.mac_name),
        is_local: true,
        reachable,
        offer,
    }];
    macs.extend(others?);
    Ok(LaunchOptions { macs, favorites })
}

async fn other_macs(
    database: &DatabaseConnection,
    data_directory: &Path,
    selected: Option<&(Arc<AttachedHost>, String)>,
    local_mac: &str,
) -> Result<Vec<MacLaunchOptions>, String> {
    let peers = super::board_peer_health::roster(database, data_directory, local_mac)
        .await
        .map_err(|error| error.to_string())?;
    let mut names = HashMap::new();
    for peer in &peers {
        if let Some(actor) = ticketry_settings::board_actor_for_mac(database, &peer.id)
            .await
            .map_err(|error| error.to_string())?
        {
            names.insert(peer.id.clone(), actor.mac_name);
        }
    }
    let names = &names;
    Ok(
        futures_util::future::join_all(peers.iter().map(|peer| async move {
            let offer = match selected {
                Some((host, environment)) => {
                    ask(host, environment, data_directory, local_mac, &peer.id).await
                }
                None => None,
            };
            MacLaunchOptions {
                mac_id: Some(peer.id.clone()),
                name: names
                    .get(&peer.id)
                    .cloned()
                    .unwrap_or_else(|| "Another Mac".to_owned()),
                is_local: false,
                reachable: offer.is_some(),
                offer: offer.unwrap_or_default(),
            }
        }))
        .await,
    )
}

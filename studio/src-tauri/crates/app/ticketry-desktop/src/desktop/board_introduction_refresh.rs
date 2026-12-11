//! Request private peer introductions after committed membership catches up.

use std::{collections::HashSet, io, path::Path};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use ticketry_chat_host::AttachedHost;

use super::{
    board_commands::{BoardCommand, BoardCommandOutcome},
    board_introductions::{self, BoardIntroductionOffer, IntroductionIdentity},
    board_join_session::paired_identity,
    board_transport::{active_mac, dial_command, is_sharing},
};

// 128-byte identifiers, two tags and three identities per offer fit
// comfortably inside Board Link's 16 KiB command response.
pub(super) const PAGE_SIZE: usize = 8;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IntroductionRequest {
    pub(super) missing: Vec<String>,
}

pub(super) async fn offer(
    database: &DatabaseConnection,
    directory: &Path,
    local: &str,
    environment: &str,
    candidate: &str,
    request: IntroductionRequest,
) -> io::Result<Vec<BoardIntroductionOffer>> {
    if !valid_page(&request.missing)
        || !is_sharing(database, local).await?
        || !active_mac(database, candidate).await?
    {
        return Err(refused());
    }

    let issuer = IntroductionIdentity {
        mac_id: local.to_owned(),
        environment_id: environment.to_owned(),
    };
    let candidate = paired_identity(directory, local, candidate).map_err(io::Error::other)?;
    let mut offers = Vec::new();
    for target in request.missing {
        if active_mac(database, &target).await? {
            offers.extend(board_introductions::issue(
                directory, &issuer, &candidate, &target,
            ));
        }
    }
    Ok(offers)
}

pub(super) async fn refresh(
    database: &DatabaseConnection,
    directory: &Path,
    local: &str,
    environment: &str,
    host: &AttachedHost,
    sponsor: &str,
    missing: Vec<String>,
) -> io::Result<()> {
    let issuer = paired_identity(directory, local, sponsor).map_err(io::Error::other)?;
    let command = BoardCommand::RefreshIntroductions(IntroductionRequest {
        missing: missing.clone(),
    });
    let connection = dial_command(host, environment, directory, local, sponsor).await?;
    let BoardCommandOutcome::Introductions(offers) = connection.request(&command).await? else {
        return Err(refused());
    };
    let candidate = IntroductionIdentity {
        mac_id: local.to_owned(),
        environment_id: environment.to_owned(),
    };
    save_response(database, directory, &issuer, &candidate, &missing, &offers).await
}

async fn save_response(
    database: &DatabaseConnection,
    directory: &Path,
    issuer: &IntroductionIdentity,
    candidate: &IntroductionIdentity,
    missing: &[String],
    offers: &[BoardIntroductionOffer],
) -> io::Result<()> {
    if !is_sharing(database, &candidate.mac_id).await?
        || !active_mac(database, &issuer.mac_id).await?
    {
        return Err(refused());
    }
    let mut recipients = HashSet::new();
    for offer in offers {
        let target = &offer.recipient.mac_id;
        if !missing.contains(target) || !recipients.insert(target) {
            return Err(refused());
        }
    }
    let departed = ticketry_settings::departed_board_mac_ids(database)
        .await
        .map_err(io::Error::other)?;
    if departed.contains(&issuer.mac_id) || departed.contains(&candidate.mac_id) {
        return Err(refused());
    }
    let mut first_error = None;
    for offer in offers {
        if active_mac(database, &offer.recipient.mac_id).await? {
            if let Err(error) = board_introductions::remember_refreshed(
                directory,
                issuer.as_peer(),
                candidate.as_peer(),
                offer,
                &departed,
            ) {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn valid_page(missing: &[String]) -> bool {
    (1..=PAGE_SIZE).contains(&missing.len())
        && missing.iter().all(|id| {
            (1..=128).contains(&id.len())
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        && missing.iter().collect::<HashSet<_>>().len() == missing.len()
}

fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Board introduction refresh refused",
    )
}

#[cfg(test)]
#[path = "board_introduction_refresh_tests.rs"]
mod tests;

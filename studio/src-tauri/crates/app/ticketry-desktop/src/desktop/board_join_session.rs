//! Connect an authenticated enrollment to the existing Board join transactions.

use std::path::Path;

use sea_orm::{DatabaseConnection, DbErr, EntityTrait, QueryOrder};
use serde::{Deserialize, Serialize};
use ticketry_board_link::{AuthenticatedBoardJoin, BoardPeerIdentity, EstablishedPair};
use ticketry_board_sync::{read_board_join_offer, write_board_join_offer};
use ticketry_entities::{BoardMacColumn, BoardMacEntity};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    BoardJoinError, BoardJoinOffer, JoinBoardRequest, JoinedBoard, join_shared_board,
    prepare_board_join_offer,
};
use tokio::io::{AsyncRead, AsyncWrite};

use super::board_io_deadline::BoardIoDeadline;
use super::board_introductions::{self, BoardIntroductionOffer, IntroductionIdentity};
use super::board_join_quiescence::DesktopJoinQuiescence;

#[derive(Deserialize, Serialize)]
struct JoinOffer {
    #[serde(flatten)]
    board: BoardJoinOffer,
    #[serde(default)]
    introductions: Vec<BoardIntroductionOffer>,
}

/// Serve the grant and snapshot to the Board Mac authenticated by the link.
/// Retries use the joining Mac's prepared identity as the stable grant key.
pub(super) async fn serve_board_join<S>(
    database: &DatabaseConnection,
    data_directory: &Path,
    local: &str,
    local_environment: &str,
    link: AuthenticatedBoardJoin<S>,
) -> Result<(), DbErr>
where
    S: AsyncWrite + Unpin,
{
    let (recipient, stream) = link.into_parts();
    let mut stream = BoardIoDeadline::new(stream);
    let candidate = paired_identity(data_directory, local, &recipient)?;
    let issuer = IntroductionIdentity {
        mac_id: local.to_owned(),
        environment_id: local_environment.to_owned(),
    };
    let board = prepare_board_join_offer(database, &recipient, &recipient).await?;
    let departed = ticketry_settings::departed_board_mac_ids(database).await?;
    let introductions = BoardMacEntity::find()
        .order_by_asc(BoardMacColumn::Id)
        .all(database)
        .await?
        .into_iter()
        .filter(|peer| !departed.contains(&peer.id))
        .filter_map(|peer| {
            board_introductions::issue(data_directory, &issuer, &candidate, &peer.id)
        })
        .collect();
    let offer = JoinOffer {
        board,
        introductions,
    };
    write_board_join_offer(&mut stream, &offer).await
}

/// Replace the local board after its user confirmed the join. The existing
/// Work Management command validates the offer and owns the backup and commit.
pub(super) async fn join_board_over_link<S>(
    database: &DatabaseConnection,
    data_directory: &Path,
    joining_mac_id: &str,
    local_environment: &str,
    link: AuthenticatedBoardJoin<S>,
    mac_name: &str,
    person: BoardPersonChoice,
    accepts_remote_launches: Option<bool>,
) -> Result<JoinedBoard, BoardJoinError>
where
    S: AsyncRead + Unpin,
{
    let (source, mut stream) = link.into_parts();
    let offer: JoinOffer = read_board_join_offer(&mut stream).await?;
    let issuer = paired_identity(data_directory, joining_mac_id, &source)?;
    // Stage under the prepared incarnation before committing its membership.
    // A refused join leaves these offers inert, and a retry can reuse them.
    board_introductions::remember(
        data_directory,
        issuer.as_peer(),
        BoardPeerIdentity {
            mac_id: joining_mac_id,
            environment_id: local_environment,
        },
        &offer.introductions,
    )
    .map_err(introduction_error)?;
    join_shared_board(
        database,
        JoinBoardRequest {
            data_directory,
            joining_mac_id,
            authenticated_peer: &source,
            snapshot: &offer.board.snapshot,
            numbers: &offer.board.numbers,
            mac_name,
            person,
            accepts_remote_launches,
            pending_work: &DesktopJoinQuiescence,
        },
    )
    .await
}

pub(super) fn paired_identity(
    directory: &Path,
    local: &str,
    peer: &str,
) -> Result<IntroductionIdentity, DbErr> {
    let environment_id = EstablishedPair::peer_environment(directory, local, peer)
        .map_err(introduction_error)?
        .ok_or_else(|| {
            DbErr::Custom("Board join is missing its authenticated T3 binding".into())
        })?;
    Ok(IntroductionIdentity {
        mac_id: peer.to_owned(),
        environment_id,
    })
}

fn introduction_error(error: std::io::Error) -> DbErr {
    DbErr::Custom(format!("Board join introductions: {error}"))
}

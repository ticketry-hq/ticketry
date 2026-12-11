use sea_orm::{DatabaseConnection, DbErr};
use serde::{Deserialize, Serialize};
use ticketry_board_sync::{snapshot_for_join_in, JoinSnapshot};

use super::{
    database::begin_write,
    number_reserves::{grant_join_numbers_in, BoardNumberGrant},
};

/// The board data and number authority sent to an authenticated joining Mac.
#[derive(Debug, Deserialize, Serialize)]
pub struct BoardJoinOffer {
    pub snapshot: JoinSnapshot,
    pub numbers: BoardNumberGrant,
}

/// Reserve numbers and pin a snapshot against the same source-board state.
/// The link owner supplies the authenticated Mac and its join request ID.
pub async fn prepare_board_join_offer(
    database: &DatabaseConnection,
    request_id: &str,
    authenticated_recipient: &str,
) -> Result<BoardJoinOffer, DbErr> {
    let tx = begin_write(database).await?;
    let numbers = grant_join_numbers_in(&tx, request_id, authenticated_recipient).await?;
    let snapshot = snapshot_for_join_in(&tx, authenticated_recipient).await?;
    tx.commit().await?;
    Ok(BoardJoinOffer { snapshot, numbers })
}

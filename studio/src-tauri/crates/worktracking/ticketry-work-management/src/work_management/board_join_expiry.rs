//! A refused join leaves locally so a new join can prepare a fresh identity.

use sea_orm::{DatabaseConnection, DbErr};

use super::{board_membership::leave_board_in, database::begin_write};

pub async fn leave_after_lapsed_join(database: &DatabaseConnection) -> Result<(), DbErr> {
    let tx = begin_write(database).await?;
    if ticketry_board_sync::board_join_lapsed(&tx).await? {
        leave_board_in(&tx).await?;
    }
    tx.commit().await
}

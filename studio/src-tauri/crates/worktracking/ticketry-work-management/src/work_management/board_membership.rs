//! Local leave and remove commands share one durable membership authority.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
};

use super::{
    database::begin_write,
    number_reserves::number_return::{self, BoardLeaveReceipt},
};

pub async fn leave_board(database: &DatabaseConnection) -> Result<bool, DbErr> {
    let tx = begin_write(database).await?;
    let wrote = leave_board_in(&tx).await?;
    tx.commit().await?;
    Ok(wrote)
}

pub(super) async fn leave_board_in(tx: &DatabaseTransaction) -> Result<bool, DbErr> {
    let mac_id = ticketry_settings::local_board_mac_id(tx)
        .await?
        .ok_or_else(|| DbErr::Custom("this Mac does not share a board".into()))?;
    record(tx, &mac_id, &mac_id, "leave").await
}

pub async fn remove_board_mac(database: &DatabaseConnection, target: &str) -> Result<bool, DbErr> {
    let tx = begin_write(database).await?;
    let actor = ticketry_settings::local_board_mac_id(&tx)
        .await?
        .ok_or_else(|| DbErr::Custom("this Mac does not share a board".into()))?;
    if target == actor {
        return Err(DbErr::Custom("use Leave to disconnect this Mac".into()));
    }
    if ticketry_settings::has_departed(&tx, &actor).await? {
        return Err(DbErr::Custom("this Mac no longer shares this board".into()));
    }
    let wrote = record(&tx, &actor, target, "remove").await?;
    tx.commit().await?;
    Ok(wrote)
}

/// Prepare and persist a connected leave. The authenticated link can retry
/// sending the same receipt even though normal synchronization has stopped.
pub async fn leave_board_for_peer(
    db: &DatabaseConnection,
    operation_id: &str,
    peer: &str,
) -> Result<BoardLeaveReceipt, DbErr> {
    let tx = begin_write(db).await?;
    let local = connected_members(&tx, peer).await?;
    let receipt = number_return::prepare(&tx, operation_id, &local, peer).await?;
    record(&tx, &local, &local, "leave").await?;
    tx.commit().await?;
    Ok(receipt)
}

/// Returns the exact prepared receipt and its local acknowledgement state.
pub async fn board_leave_delivery(
    db: &DatabaseConnection,
    operation_id: &str,
) -> Result<Option<(BoardLeaveReceipt, bool)>, DbErr> {
    let Some(local) = ticketry_settings::local_board_mac_id(db).await? else {
        return Ok(None);
    };
    number_return::delivery(db, operation_id, &local).await
}

/// Records a successful response from the original authenticated recipient.
pub async fn acknowledge_board_leave(
    db: &DatabaseConnection,
    operation_id: &str,
    peer: &str,
) -> Result<(), DbErr> {
    let tx = begin_write(db).await?;
    let local = connected_members(&tx, peer).await?;
    number_return::acknowledge(&tx, operation_id, &local, peer).await?;
    tx.commit().await
}

/// Apply a durable leave receipt from its already authenticated author.
pub async fn accept_board_leave(
    db: &DatabaseConnection,
    peer: &str,
    receipt: &BoardLeaveReceipt,
) -> Result<bool, DbErr> {
    let tx = begin_write(db).await?;
    let local = connected_members(&tx, peer).await?;
    let accepted = number_return::receive(&tx, peer, &local, receipt).await?;
    if accepted {
        record(&tx, &local, peer, "remove").await?;
    }
    tx.commit().await?;
    Ok(accepted)
}

async fn connected_members(tx: &DatabaseTransaction, peer: &str) -> Result<String, DbErr> {
    let local = ticketry_settings::local_board_mac_id(tx)
        .await?
        .ok_or_else(|| DbErr::Custom("this Mac does not share a board".into()))?;
    let members = tx.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT 1 FROM board_macs a JOIN board_macs b WHERE a.id = ? AND b.id = ? AND a.id <> b.id",
        [local.as_str().into(), peer.into()],
    )).await?;
    if members.is_none() {
        return Err(DbErr::Custom(
            "Board Mac does not exist on this board".into(),
        ));
    }
    Ok(local)
}

async fn record(
    tx: &DatabaseTransaction,
    actor: &str,
    target: &str,
    kind: &str,
) -> Result<bool, DbErr> {
    if ticketry_settings::has_departed(tx, target).await? {
        return Ok(false);
    }
    let id = uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_OID,
        serde_json::json!(["board-mac-departure", actor, target, kind])
            .to_string()
            .as_bytes(),
    )
    .simple()
    .to_string();
    let result = tx
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_mac_departures(id, target_mac_id, author_mac_id, kind)
         SELECT ?, target.id, actor.id, ?
         FROM board_macs target JOIN board_macs actor WHERE target.id = ? AND actor.id = ?",
            [id.into(), kind.into(), target.into(), actor.into()],
        ))
        .await?;
    if result.rows_affected() == 0 {
        return Err(DbErr::Custom(
            "Board Mac does not exist on this board".into(),
        ));
    }
    Ok(true)
}

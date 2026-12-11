//! Prepare a join identity without altering the installed board. Adoption
//! rotates a departed identity inside the same transaction as replacement.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
};
use ticketry_settings::{
    has_departed, local_board_mac_id, prepared_board_join_identity,
    save_prepared_board_join_identity_in, shares_active_board,
};

use super::database::begin_write;

/// Reserve a stable receiver ID after the user confirms which Board Mac to
/// join. An interrupted retry for that source reuses the same identity.
pub async fn prepare_board_join_identity(
    database: &DatabaseConnection,
    source_mac_id: &str,
) -> Result<String, DbErr> {
    if !valid_id(source_mac_id) {
        return Err(DbErr::Custom("invalid source Board Mac identity".into()));
    }
    let tx = begin_write(database).await?;
    let current = local_board_mac_id(&tx).await?;
    let saved = prepared_board_join_identity(&tx, source_mac_id).await?;
    if current.as_deref() == Some(source_mac_id) {
        return Err(DbErr::Custom("this Mac cannot join itself".into()));
    }
    let current_departed = match &current {
        Some(mac) => has_departed(&tx, mac).await?,
        None => false,
    };
    if shares_active_board(&tx).await? {
        if let Some(id) = saved.filter(|id| Some(id) == current.as_ref()) {
            tx.rollback().await?;
            return Ok(id);
        }
        return Err(DbErr::Custom("this Mac already shares a board".into()));
    }

    let id = match current {
        Some(mac) if !current_departed => mac,
        previous => saved
            .filter(|id| Some(id) != previous.as_ref() && id != source_mac_id && valid_id(id))
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
    };
    save_prepared_board_join_identity_in(&tx, source_mac_id, &id).await?;
    tx.commit().await?;
    Ok(id)
}

/// The join receipt path still admits the installed identity. Any replacement
/// identity must match the local preparation and may supersede only a
/// departed membership.
pub(crate) async fn verify_join_identity(
    tx: &DatabaseTransaction,
    source_mac_id: &str,
    joining_mac_id: &str,
) -> Result<Option<String>, DbErr> {
    if !valid_id(joining_mac_id)
        || joining_mac_id == source_mac_id
        || has_departed(tx, joining_mac_id).await?
    {
        return Err(stale_preparation());
    }
    let current = local_board_mac_id(tx).await?;
    if current.as_deref() == Some(joining_mac_id) {
        return Ok(None);
    }
    if prepared_board_join_identity(tx, source_mac_id)
        .await?
        .as_deref()
        != Some(joining_mac_id)
    {
        return Err(stale_preparation());
    }
    if let Some(current) = &current {
        if !has_departed(tx, current).await? {
            return Err(DbErr::Custom("this Mac already shares a board".into()));
        }
    }
    Ok(current)
}

pub(crate) async fn replace_departed_identity_in(
    tx: &DatabaseTransaction,
    departed_mac_id: &str,
    joining_mac_id: &str,
) -> Result<(), DbErr> {
    let result = tx
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE board_sync_clock SET mac_id = ? WHERE singleton = 1 AND mac_id = ?",
            [joining_mac_id.into(), departed_mac_id.into()],
        ))
        .await?;
    if result.rows_affected() != 1 {
        return Err(stale_preparation());
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn stale_preparation() -> DbErr {
    DbErr::Custom("The joining Mac no longer has this prepared identity.".into())
}

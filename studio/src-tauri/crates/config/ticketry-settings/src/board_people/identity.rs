//! Stable identity of the local installation participating in board sync.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

pub async fn local_board_mac_id(database: &impl ConnectionTrait) -> Result<Option<String>, DbErr> {
    let has_clock = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'board_sync_clock'",
        ))
        .await?
        .is_some();
    if !has_clock {
        return Ok(None);
    }
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT mac_id FROM board_sync_clock WHERE singleton = 1",
        ))
        .await?
        .map(|row| row.try_get("", "mac_id"))
        .transpose()
}

/// Claim the local identity and provide the singleton used by sync to stamp
/// changes. The caller installs its remaining replication state in the same
/// transaction.
pub async fn initialize_board_mac_identity(
    transaction: &sea_orm::DatabaseTransaction,
    mac_id: &str,
) -> Result<(), DbErr> {
    if mac_id.is_empty() || mac_id.len() > 128 {
        return Err(DbErr::Custom("invalid Board Mac identity".into()));
    }
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_sync_clock (
                singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
                mac_id TEXT NOT NULL,
                wall_override_ms INTEGER,
                physical_ms INTEGER NOT NULL DEFAULT 0,
                logical INTEGER NOT NULL DEFAULT 0,
                applying INTEGER NOT NULL DEFAULT 0 CHECK(applying IN (0, 1))
            );",
        )
        .await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR IGNORE INTO board_sync_clock(singleton, mac_id) VALUES (1, ?)",
            [mac_id.into()],
        ))
        .await?;
    if local_board_mac_id(transaction).await?.as_deref() != Some(mac_id) {
        return Err(DbErr::Custom(
            "Board Mac identity does not match this data directory".into(),
        ));
    }
    Ok(())
}

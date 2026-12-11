//! Sync startup guard. Only Work Management can allocate or grant authority.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

const MISSING: &str = "Board sync requires number authority for this Mac";

pub(crate) async fn require(db: &impl ConnectionTrait, mac_id: &str) -> Result<(), DbErr> {
    let initialized = db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='board_number_local' AND type='table')
              AND EXISTS (SELECT 1 FROM sqlite_schema WHERE name='board_number_bands' AND type='table')",
        ))
        .await?
        .is_some();
    if !initialized {
        return Err(DbErr::Custom(MISSING.into()));
    }
    let owned = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_number_local l JOIN board_number_bands b ON b.owner_mac=l.mac_id
             WHERE l.singleton=1 AND l.mac_id=?",
            [mac_id.into()],
        ))
        .await?
        .is_some();
    if !owned {
        return Err(DbErr::Custom(MISSING.into()));
    }
    Ok(())
}

pub(crate) async fn require_capture(db: &impl ConnectionTrait, mac_id: &str) -> Result<(), DbErr> {
    require(db, mac_id).await?;
    let captured = db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema
             WHERE type='trigger' AND name='board_sync_worktracker_issue_INSERT'",
        ))
        .await?
        .is_some();
    if !captured {
        return Err(DbErr::Custom("Board change capture is not installed".into()));
    }
    Ok(())
}

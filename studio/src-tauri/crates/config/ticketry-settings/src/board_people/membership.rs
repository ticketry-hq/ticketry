//! Durable exclusions survive a restart and preserve historical Board Mac names.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

pub const MIGRATION_ID: &str = "20261210-0079-board-membership-departure";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let tx = database.begin().await?;
    tx.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_mac_departures (
            id TEXT PRIMARY KEY NOT NULL,
            target_mac_id TEXT NOT NULL REFERENCES board_macs(id),
            author_mac_id TEXT NOT NULL REFERENCES board_macs(id),
            kind TEXT NOT NULL CHECK (kind IN ('leave', 'remove')),
            CHECK ((kind = 'leave') = (target_mac_id = author_mac_id))
         );
         CREATE INDEX IF NOT EXISTS board_mac_departures_target
             ON board_mac_departures(target_mac_id);
         CREATE TABLE IF NOT EXISTS ticketry_board_membership_migration (
             migration_id TEXT PRIMARY KEY NOT NULL
         );",
    )
    .await?;
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT OR IGNORE INTO ticketry_board_membership_migration VALUES (?)",
        [MIGRATION_ID.into()],
    ))
    .await?;
    tx.commit().await
}

pub async fn has_departed(db: &impl ConnectionTrait, mac_id: &str) -> Result<bool, DbErr> {
    if !installed(db).await? {
        return Ok(false);
    }
    Ok(db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_mac_departures WHERE target_mac_id = ?",
            [mac_id.into()],
        ))
        .await?
        .is_some())
}

/// A store without the departure table has no departed Board Macs.
pub async fn departed_board_mac_ids(database: &DatabaseConnection) -> Result<Vec<String>, DbErr> {
    if !installed(database).await? {
        return Ok(Vec::new());
    }
    database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT DISTINCT target_mac_id FROM board_mac_departures ORDER BY target_mac_id",
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get("", "target_mac_id"))
        .collect()
}

/// Whether this Mac is a current member of a shared board. A Mac that left
/// or was removed keeps its old identity until it joins another board.
pub async fn shares_active_board(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    match crate::local_board_actor(db).await? {
        Some(actor) => Ok(!has_departed(db, &actor.mac_id).await?),
        None => Ok(false),
    }
}

async fn installed(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'board_mac_departures'",
        ))
        .await?
        .is_some())
}

#[cfg(test)]
mod tests {
    use sea_orm::Database;

    use super::*;

    #[tokio::test]
    async fn a_store_without_departures_has_no_departed_macs() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        assert!(departed_board_mac_ids(&db).await.unwrap().is_empty());
        assert!(!has_departed(&db, "mac").await.unwrap());
        assert!(!shares_active_board(&db).await.unwrap());

        db.execute_unprepared(
            "CREATE TABLE board_mac_departures (target_mac_id TEXT);
             INSERT INTO board_mac_departures VALUES ('gone'), ('gone');",
        )
        .await
        .unwrap();
        assert_eq!(departed_board_mac_ids(&db).await.unwrap(), ["gone"]);
        assert!(has_departed(&db, "gone").await.unwrap());
    }
}

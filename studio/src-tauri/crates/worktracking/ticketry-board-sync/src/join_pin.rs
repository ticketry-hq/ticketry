//! Holds the source journal after the earliest snapshot offered to a Mac.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};

use crate::clock::WALL_MILLIS;

const OFFER_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

pub(crate) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_sync_join_pins (
            peer_id TEXT PRIMARY KEY,
            snapshot_after INTEGER NOT NULL CHECK(snapshot_after >= 0),
            offer_generation TEXT NOT NULL DEFAULT '',
            offered_ms INTEGER NOT NULL DEFAULT 0,
            lapsed INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS board_sync_join_fences (
            joiner_id TEXT NOT NULL,
            peer_id TEXT NOT NULL,
            received_through INTEGER NOT NULL CHECK(received_through >= 0),
            PRIMARY KEY(joiner_id, peer_id)
         )",
    )
    .await?;
    for (column, definition) in [
        ("offer_generation", "TEXT NOT NULL DEFAULT ''"),
        ("offered_ms", "INTEGER NOT NULL DEFAULT 0"),
        ("lapsed", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        if db
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM pragma_table_info('board_sync_join_pins') WHERE name = ?",
                [column.into()],
            ))
            .await?
            .is_none()
        {
            db.execute_unprepared(&format!(
                "ALTER TABLE board_sync_join_pins ADD COLUMN {column} {definition}"
            ))
            .await?;
        }
    }
    let old_pins = db
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT peer_id FROM board_sync_join_pins WHERE offer_generation = ''",
        ))
        .await?;
    for pin in old_pins {
        let peer: String = pin.try_get("", "peer_id")?;
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "UPDATE board_sync_join_pins SET offer_generation = ?,
                     offered_ms = (SELECT {WALL_MILLIS} FROM board_sync_clock WHERE singleton = 1)
                     WHERE peer_id = ?"
            ),
            [new_generation().into(), peer.into()],
        ))
        .await?;
    }
    // Old offers recorded no peer cursors. Their missing fences cap receipt at zero.
    Ok(())
}

pub(crate) enum OfferState {
    Live(String),
    Lapsed,
    None,
}

pub(crate) async fn offer_state(
    db: &impl ConnectionTrait,
    peer: &str,
) -> Result<(bool, OfferState), DbErr> {
    // Concurrent enrollment can insert membership and remove the pin together.
    // Read both in one statement. Check the deadline even if the source has
    // had no successful sync round to sweep an abandoned offer.
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "SELECT EXISTS(SELECT 1 FROM board_macs WHERE id = ?1) AS enrolled,
                    pin.offer_generation, pin.lapsed,
                    COALESCE(pin.offered_ms + {OFFER_TTL_MS} < (
                        SELECT {WALL_MILLIS} FROM board_sync_clock WHERE singleton = 1
                    ), 0) AS past_deadline
             FROM (SELECT 1) LEFT JOIN board_sync_join_pins pin ON pin.peer_id = ?1"
            ),
            [peer.into()],
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("Board join offer state is unavailable".into()))?;
    let enrolled: bool = row.try_get("", "enrolled")?;
    let generation: Option<String> = row.try_get("", "offer_generation")?;
    let offer = match generation {
        None => OfferState::None,
        Some(_)
            if row.try_get::<bool>("", "lapsed")?
                || (!enrolled && row.try_get::<bool>("", "past_deadline")?) =>
        {
            OfferState::Lapsed
        }
        Some(generation) => OfferState::Live(generation),
    };
    Ok((enrolled, offer))
}

pub(crate) async fn reserve(
    tx: &DatabaseTransaction,
    local: &str,
    peer: &str,
) -> Result<String, DbErr> {
    if peer == local
        || tx
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM board_number_bands WHERE owner_mac = ?",
                [peer.into()],
            ))
            .await?
            .is_none()
    {
        return Err(DbErr::Custom(
            "Join requires the recipient's committed number grant".into(),
        ));
    }
    let (enrolled, offer) = offer_state(tx, peer).await?;
    if let OfferState::Live(generation) = offer {
        return Ok(generation);
    }
    if enrolled {
        // Work Management can serve an idempotent retry of a completed join.
        // That recipient already has membership and needs no new pin.
        return Ok(new_generation());
    }
    delete(tx, peer).await?;
    let generation = new_generation();
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        format!("INSERT INTO board_sync_join_pins(peer_id, snapshot_after, offer_generation, offered_ms)
                 SELECT ?, COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'board_sync_changes'), 0),
                        ?, {WALL_MILLIS}
                 FROM board_sync_clock WHERE singleton = 1"),
        [peer.into(), generation.as_str().into()],
    )).await?;
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_sync_join_fences(joiner_id, peer_id, received_through)
         SELECT ?, peer_id, received_through FROM board_sync_peers",
        [peer.into()],
    ))
    .await?;
    Ok(generation)
}

pub(crate) async fn release_if_enrolled(
    db: &impl ConnectionTrait,
    peer: &str,
    acknowledged: i64,
) -> Result<(), DbErr> {
    let released = db
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "DELETE FROM board_sync_join_pins WHERE peer_id = ? AND snapshot_after <= ?
         AND EXISTS (SELECT 1 FROM board_macs WHERE id = ?)",
            [peer.into(), acknowledged.into(), peer.into()],
        ))
        .await?;
    if released.rows_affected() > 0 {
        delete_fences(db, peer).await?;
    }
    Ok(())
}

pub(crate) async fn lapse_expired(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(&format!(
        "UPDATE board_sync_join_pins SET lapsed = 1
         WHERE lapsed = 0 AND offered_ms + {OFFER_TTL_MS} < (
             SELECT {WALL_MILLIS} FROM board_sync_clock WHERE singleton = 1
         ) AND NOT EXISTS (SELECT 1 FROM board_macs WHERE id = peer_id)"
    ))
    .await?;
    Ok(())
}

async fn delete(db: &impl ConnectionTrait, peer: &str) -> Result<(), DbErr> {
    delete_fences(db, peer).await?;
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "DELETE FROM board_sync_join_pins WHERE peer_id = ?",
        [peer.into()],
    ))
    .await?;
    Ok(())
}

async fn delete_fences(db: &impl ConnectionTrait, peer: &str) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "DELETE FROM board_sync_join_fences WHERE joiner_id = ?",
        [peer.into()],
    ))
    .await?;
    Ok(())
}

fn new_generation() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use sea_orm::{Database, TransactionTrait};

    use super::*;

    #[tokio::test]
    async fn legacy_pins_are_backfilled_once_and_live_pins_keep_their_first_fence() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_sync_clock(singleton INTEGER PRIMARY KEY, wall_override_ms INTEGER);
             INSERT INTO board_sync_clock VALUES (1, 100);
             CREATE TABLE board_sync_join_pins(peer_id TEXT PRIMARY KEY, snapshot_after INTEGER);
             INSERT INTO board_sync_join_pins VALUES ('enrolled', 4);
             CREATE TABLE board_sync_changes(sequence INTEGER PRIMARY KEY AUTOINCREMENT);
             INSERT INTO board_sync_changes VALUES (5);
             CREATE TABLE board_sync_peers(peer_id TEXT PRIMARY KEY, received_through INTEGER);
             INSERT INTO board_sync_peers VALUES ('upstream', 10);
             CREATE TABLE board_number_bands(owner_mac TEXT PRIMARY KEY);
             INSERT INTO board_number_bands VALUES ('pending');
             CREATE TABLE board_macs(id TEXT PRIMARY KEY);
             INSERT INTO board_macs VALUES ('enrolled');",
        ).await.unwrap();
        install(&db).await.unwrap();
        let (_, OfferState::Live(legacy)) = offer_state(&db, "enrolled").await.unwrap() else {
            panic!("legacy pin must remain live");
        };
        assert!(uuid::Uuid::parse_str(&legacy).is_ok());
        let tx = db.begin().await.unwrap();
        let generation = reserve(&tx, "source", "pending").await.unwrap();
        tx.execute_unprepared(
            "DELETE FROM board_sync_peers;
             INSERT INTO board_sync_peers VALUES ('new-peer', 20);",
        )
        .await
        .unwrap();
        assert_eq!(reserve(&tx, "source", "pending").await.unwrap(), generation);
        assert_eq!(fences(&tx).await, [("upstream".into(), 10)]);
        tx.execute_unprepared(&format!(
            "UPDATE board_sync_clock SET wall_override_ms = {}",
            100 + OFFER_TTL_MS + 1,
        ))
        .await
        .unwrap();
        install(&tx).await.unwrap();
        assert!(matches!(
            offer_state(&tx, "pending").await.unwrap(),
            (false, OfferState::Lapsed)
        ));
        lapse_expired(&tx).await.unwrap();
        tx.execute_unprepared("UPDATE board_sync_clock SET wall_override_ms = 100")
            .await
            .unwrap();

        assert!(matches!(offer_state(&tx, "enrolled").await.unwrap(),
            (true, OfferState::Live(saved)) if saved == legacy));
        assert!(matches!(
            offer_state(&tx, "pending").await.unwrap(),
            (false, OfferState::Lapsed)
        ));
        let next = reserve(&tx, "source", "pending").await.unwrap();
        assert_ne!(generation, next);
        assert_eq!(fences(&tx).await, [("new-peer".into(), 20)]);
        tx.execute_unprepared("INSERT INTO board_macs VALUES ('pending')")
            .await
            .unwrap();
        release_if_enrolled(&tx, "pending", 4).await.unwrap();
        assert_eq!(fences(&tx).await, [("new-peer".into(), 20)]);
        release_if_enrolled(&tx, "pending", 5).await.unwrap();
        assert!(fences(&tx).await.is_empty());
        tx.commit().await.unwrap();
    }

    async fn fences(db: &impl ConnectionTrait) -> Vec<(String, i64)> {
        db.query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT peer_id, received_through FROM board_sync_join_fences WHERE joiner_id = 'pending' ORDER BY peer_id",
        )).await.unwrap().into_iter().map(|row| (
            row.try_get("", "peer_id").unwrap(), row.try_get("", "received_through").unwrap(),
        )).collect()
    }
}

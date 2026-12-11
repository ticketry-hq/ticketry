//! Durable observations of another Mac's committed receive cursor.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, Serialize, Deserialize)]
pub(crate) struct Acknowledgement {
    /// Latest sequence from this connection's peer that this Mac committed.
    pub received_through: i64,
    /// This Mac's own log head when it reported that committed receipt.
    /// Reclamation waits until the receiver has drained this coordinate.
    pub drain_through: i64,
    /// Receive cursor capped by the earliest snapshot still offered to a joiner.
    pub settled_through: i64,
}

pub(crate) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_sync_peer_acks (
            peer_id TEXT PRIMARY KEY,
            received_through INTEGER NOT NULL CHECK(received_through >= 0),
            drain_through INTEGER NOT NULL CHECK(drain_through >= 0),
            pending_settled INTEGER NOT NULL DEFAULT 0,
            pending_drain INTEGER NOT NULL DEFAULT 0,
            retained_bound INTEGER NOT NULL DEFAULT 0
         )",
    )
    .await?;
    for column in ["pending_settled", "pending_drain", "retained_bound"] {
        if db
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM pragma_table_info('board_sync_peer_acks') WHERE name = ?",
                [column.into()],
            ))
            .await?
            .is_none()
        {
            db.execute_unprepared(&format!(
                "ALTER TABLE board_sync_peer_acks ADD COLUMN {column} INTEGER NOT NULL DEFAULT 0"
            ))
            .await?;
        }
    }
    Ok(())
}

pub(crate) async fn observe(
    db: &impl ConnectionTrait,
    peer: &str,
) -> Result<Acknowledgement, DbErr> {
    let result = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "WITH cursor AS (
                SELECT COALESCE((SELECT received_through FROM board_sync_peers WHERE peer_id = ?1), 0)
                       AS received_through
             )
             SELECT received_through,
                    COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'board_sync_changes'), 0)
                        AS drain_through,
                    MIN(received_through, COALESCE((
                        SELECT MIN(COALESCE(f.received_through, 0))
                        FROM board_sync_join_pins pin
                        LEFT JOIN board_sync_join_fences f ON f.joiner_id = pin.peer_id AND f.peer_id = ?1
                        WHERE pin.lapsed = 0 AND pin.peer_id <> ?1
                          AND NOT EXISTS (SELECT 1 FROM board_mac_departures d WHERE d.target_mac_id = pin.peer_id)
                    ), received_through)) AS settled_through
             FROM cursor",
            [peer.into()],
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("Board stream coordinates are unavailable".into()))?;
    Ok(Acknowledgement {
        received_through: result.try_get("", "received_through")?,
        drain_through: result.try_get("", "drain_through")?,
        settled_through: result.try_get("", "settled_through")?,
    })
}

pub(crate) async fn remember(
    db: &impl ConnectionTrait,
    peer: &str,
    ack: Acknowledgement,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_sync_peer_acks(peer_id, received_through, drain_through)
         VALUES (?, ?, ?)
         ON CONFLICT(peer_id) DO UPDATE SET
             received_through = excluded.received_through,
             drain_through = MAX(excluded.drain_through, board_sync_peer_acks.drain_through)
         WHERE excluded.received_through > board_sync_peer_acks.received_through",
        [
            peer.into(),
            ack.received_through.into(),
            ack.drain_through.into(),
        ],
    ))
    .await?;
    // Keep the pending pair together until its specific remote head drains.
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_sync_peer_acks SET pending_settled = ?1, pending_drain = ?2
         WHERE peer_id = ?3 AND pending_settled <= retained_bound AND ?1 > retained_bound",
        [
            ack.settled_through.into(),
            ack.drain_through.into(),
            peer.into(),
        ],
    ))
    .await?;
    Ok(())
}

pub(crate) async fn promote(db: &impl ConnectionTrait, peer: &str) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_sync_peer_acks SET retained_bound = pending_settled
         WHERE peer_id = ?1 AND pending_settled > retained_bound
           AND pending_drain <= COALESCE((SELECT received_through FROM board_sync_peers WHERE peer_id = ?1), 0)",
        [peer.into()],
    )).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_replayed_acknowledgement_cannot_lower_the_durable_drain_barrier() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        install(&db).await.unwrap();
        let ack = |received_through, drain_through| Acknowledgement {
            received_through,
            drain_through,
            settled_through: received_through,
        };
        remember(&db, "peer", ack(10, 25)).await.unwrap();
        remember(&db, "peer", ack(9, 40)).await.unwrap();
        remember(&db, "peer", ack(11, 20)).await.unwrap();
        let saved = db.query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT received_through, drain_through FROM board_sync_peer_acks WHERE peer_id = 'peer'",
        )).await.unwrap().unwrap();
        assert_eq!(saved.try_get::<i64>("", "received_through").unwrap(), 11);
        assert_eq!(saved.try_get::<i64>("", "drain_through").unwrap(), 25);
    }

    #[tokio::test]
    async fn a_pending_pair_stays_fixed_until_its_drain_promotes_it() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_sync_peers(peer_id TEXT PRIMARY KEY, received_through INTEGER);
             INSERT INTO board_sync_peers VALUES ('peer', 0);
             CREATE TABLE board_sync_peer_acks(peer_id TEXT PRIMARY KEY, received_through INTEGER, drain_through INTEGER);
             INSERT INTO board_sync_peer_acks VALUES ('peer', 12, 30);",
        ).await.unwrap();
        install(&db).await.unwrap();
        install(&db).await.unwrap();
        let read_pair = || async {
            let row = db.query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT pending_settled, pending_drain, retained_bound FROM board_sync_peer_acks WHERE peer_id = 'peer'",
            )).await.unwrap().unwrap();
            ["pending_settled", "pending_drain", "retained_bound"]
                .map(|column| row.try_get::<i64>("", column).unwrap())
        };
        assert_eq!(read_pair().await, [0, 0, 0]);
        let ack = |settled_through, drain_through| Acknowledgement {
            received_through: 12,
            drain_through,
            settled_through,
        };
        remember(&db, "peer", ack(4, 5)).await.unwrap();
        remember(&db, "peer", ack(8, 9)).await.unwrap();
        promote(&db, "peer").await.unwrap();
        assert_eq!(read_pair().await, [4, 5, 0]);
        db.execute_unprepared("UPDATE board_sync_peers SET received_through = 5")
            .await
            .unwrap();
        promote(&db, "peer").await.unwrap();
        assert_eq!(read_pair().await, [4, 5, 4]);
        remember(&db, "peer", ack(2, 1)).await.unwrap();
        promote(&db, "peer").await.unwrap();
        assert_eq!(read_pair().await, [4, 5, 4]);
        remember(&db, "peer", ack(8, 9)).await.unwrap();
        assert_eq!(read_pair().await, [8, 9, 4]);
        db.execute_unprepared("UPDATE board_sync_peers SET received_through = 9")
            .await
            .unwrap();
        promote(&db, "peer").await.unwrap();
        assert_eq!(read_pair().await, [8, 9, 8]);
    }

    #[tokio::test]
    async fn observation_uses_the_earliest_fence_and_excludes_the_joiners_own_pin() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_sync_changes(sequence INTEGER PRIMARY KEY AUTOINCREMENT);
             INSERT INTO board_sync_changes VALUES (16);
             CREATE TABLE board_sync_peers(peer_id TEXT PRIMARY KEY, received_through INTEGER);
             INSERT INTO board_sync_peers VALUES ('peer', 9);
             CREATE TABLE board_mac_departures(target_mac_id TEXT PRIMARY KEY);
             INSERT INTO board_mac_departures VALUES ('removed');",
        )
        .await
        .unwrap();
        crate::join_pin::install(&db).await.unwrap();
        db.execute_unprepared(
            "INSERT INTO board_sync_join_pins(peer_id, snapshot_after, offer_generation, lapsed) VALUES
                 ('peer', 0, 'peer', 0), ('other', 1, 'other', 0),
                 ('removed', 1, 'removed', 0), ('lapsed', 1, 'lapsed', 1);"
        ).await.unwrap();
        let observation = observe(&db, "peer").await.unwrap();
        assert_eq!(observation.received_through, 9);
        assert_eq!(observation.drain_through, 16);
        assert_eq!(observation.settled_through, 0);
        db.execute_unprepared("INSERT INTO board_sync_join_fences VALUES ('other', 'peer', 7)")
            .await
            .unwrap();
        assert_eq!(observe(&db, "peer").await.unwrap().settled_through, 7);
        // A second live offer with a later fence on the same peer: the
        // earliest fence still caps the settled value.
        db.execute_unprepared(
            "INSERT INTO board_sync_join_pins(peer_id, snapshot_after, offer_generation, lapsed)
                 VALUES ('later', 1, 'later', 0);
             INSERT INTO board_sync_join_fences VALUES ('later', 'peer', 8);",
        )
        .await
        .unwrap();
        assert_eq!(observe(&db, "peer").await.unwrap().settled_through, 7);
        db.execute_unprepared("DELETE FROM board_sync_join_pins WHERE peer_id = 'other'")
            .await
            .unwrap();
        assert_eq!(observe(&db, "peer").await.unwrap().settled_through, 8);
        db.execute_unprepared("DELETE FROM board_sync_join_pins WHERE peer_id = 'later'")
            .await
            .unwrap();
        assert_eq!(observe(&db, "peer").await.unwrap().settled_through, 9);
    }
}

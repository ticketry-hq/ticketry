//! The lowest local journal sequence every member and live join still needs.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

pub(crate) const ACTIVE_MEMBERS: &str = "SELECT id FROM board_macs
     UNION SELECT peer_id FROM board_sync_peers
     UNION SELECT peer_id FROM board_sync_peer_acks
     EXCEPT SELECT ?1
     EXCEPT SELECT target_mac_id FROM board_mac_departures
     EXCEPT SELECT peer_id FROM board_sync_join_pins
             WHERE lapsed = 1 AND NOT EXISTS (SELECT 1 FROM board_macs WHERE id = peer_id)";

/// Departed Macs whose frozen bound still holds the journal. A departure
/// barrier `d` is the first local envelope removing that Mac, or the head
/// when no envelope is held. It passes once every active member's retained
/// bound reaches it: by then each member has received the removal and this
/// Mac has drained everything they accepted from the departed Mac before it.
/// Expects `active(mac_id)` and binds `?1` to the local Mac. The unary `+`
/// drops the column's TEXT affinity, so SQLite can use the expression index.
pub(crate) const DEPARTING: &str = "SELECT departed.mac_id,
         COALESCE(acks.retained_bound, 0) AS bound
     FROM (
         SELECT DISTINCT target_mac_id AS mac_id FROM board_mac_departures
         WHERE target_mac_id <> ?1
     ) departed
     LEFT JOIN board_sync_peer_acks acks ON acks.peer_id = departed.mac_id
     WHERE (
         SELECT MIN(COALESCE(member.retained_bound, 0))
         FROM active LEFT JOIN board_sync_peer_acks member ON member.peer_id = active.mac_id
     ) < COALESCE(
         (SELECT MIN(sequence) FROM board_sync_changes
          WHERE table_name = 'board_mac_departures'
            AND json_extract(row_json, '$.target_mac_id') = +departed.mac_id),
         (SELECT seq FROM sqlite_sequence WHERE name = 'board_sync_changes'),
         0
     )";

pub(super) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE INDEX IF NOT EXISTS board_sync_changes_departure_target
           ON board_sync_changes(json_extract(row_json, '$.target_mac_id'), sequence)
           WHERE table_name = 'board_mac_departures'",
    )
    .await?;
    Ok(())
}

/// The floor query. Binds `?1` to the local Mac.
fn floor_sql() -> String {
    format!(
        "WITH active(mac_id) AS ({ACTIVE_MEMBERS})
         SELECT (SELECT MIN(bound) FROM (
             SELECT COALESCE(acks.retained_bound, 0) AS bound
             FROM active LEFT JOIN board_sync_peer_acks acks ON acks.peer_id = active.mac_id
             UNION ALL
             SELECT bound FROM ({DEPARTING})
             UNION ALL
             SELECT pin.snapshot_after FROM board_sync_join_pins pin
             WHERE pin.lapsed = 0 AND NOT EXISTS (
                 SELECT 1 FROM board_mac_departures d WHERE d.target_mac_id = pin.peer_id
             )
         )) AS floor WHERE EXISTS (SELECT 1 FROM active)"
    )
}

/// Nothing is reclaimed when no active member exists or the floor is zero.
pub(super) async fn read(tx: &impl ConnectionTrait, local: &str) -> Result<Option<i64>, DbErr> {
    let floor = tx
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            floor_sql(),
            [local.into()],
        ))
        .await?;
    let Some(record) = floor else { return Ok(None) };
    let floor: Option<i64> = record.try_get("", "floor")?;
    Ok(floor.filter(|floor| *floor > 0))
}

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectionTrait, TransactionTrait};

    use super::super::{compact, install};

    #[tokio::test]
    async fn reclaims_before_the_slowest_drained_peer_and_join_pin() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_sync_changes (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT, change_id TEXT, mac_id TEXT,
                physical_ms INTEGER, logical INTEGER, table_name TEXT, row_id TEXT, fields TEXT,
                row_json TEXT, seen_json TEXT, present INTEGER, author_json TEXT
             );
             CREATE TABLE board_macs (id TEXT PRIMARY KEY);
             CREATE TABLE board_mac_departures (target_mac_id TEXT PRIMARY KEY);
             CREATE TABLE board_sync_peers (peer_id TEXT PRIMARY KEY, received_through INTEGER);
             CREATE TABLE board_sync_frontier (mac_id TEXT PRIMARY KEY, physical_ms INTEGER, logical INTEGER);
             INSERT INTO board_sync_frontier VALUES ('local', 107, 0);
             CREATE TABLE worktracker_issue (id TEXT PRIMARY KEY);
             INSERT INTO worktracker_issue VALUES ('ticket');
             INSERT INTO board_macs VALUES ('local'), ('peer'), ('offline');",
        )
        .await
        .unwrap();
        crate::acknowledgement::install(&db).await.unwrap();
        crate::join_pin::install(&db).await.unwrap();
        install(&db).await.unwrap();
        db.execute_unprepared(
            r#"INSERT INTO board_sync_changes VALUES
                (1,'old-folder','local',100,0,'board_module_folder_presence','folder',
                    '["available"]','{"available":0}','{}',1,NULL),
                (2,'old-ticket','local',101,0,'worktracker_issue','ticket',
                    '["name"]','{"name":"Other"}','{}',1,NULL),
                (3,'old-run','local',102,0,'board_run_presence','run',
                    '["state"]','{"state":"running"}','{}',1,NULL),
                (4,'old-worktree','local',103,0,'board_worktree_presence','worktree',
                    '["available"]','{"available":0}','{}',1,NULL),
                (5,'new-folder','local',104,0,'board_module_folder_presence','folder',
                    '["available"]','{"available":1}','{"local":[100,0]}',1,NULL),
                (6,'new-ticket','local',105,0,'worktracker_issue','ticket',
                    '["name"]','{"name":"Current"}','{"local":[101,0]}',1,NULL),
                (7,'new-run','local',106,0,'board_run_presence','run',
                    '["state"]','{"state":"exited"}','{"local":[102,0]}',1,NULL),
                (8,'new-worktree','local',107,0,'board_worktree_presence','worktree',
                    '["available"]','{"available":1}','{"local":[103,0]}',1,NULL);
             INSERT INTO board_sync_peer_acks(peer_id, received_through, drain_through, pending_settled, pending_drain) VALUES ('peer', 8, 3, 8, 3);
             INSERT INTO board_sync_peers VALUES ('peer', 2);
             INSERT INTO board_sync_join_pins(peer_id, snapshot_after) VALUES ('pending', 0), ('removed', 0);
             INSERT INTO board_sync_join_pins(peer_id, snapshot_after, lapsed) VALUES ('abandoned', 0, 1);
             INSERT INTO board_mac_departures VALUES ('removed');"#,
        )
        .await
        .unwrap();

        let tx = db.begin().await.unwrap();
        compact(&tx, "local").await.unwrap();
        assert_eq!(held(&tx).await, [1, 2, 3, 4, 5, 6, 7, 8]);
        tx.execute_unprepared("INSERT INTO board_sync_peer_acks(peer_id, received_through, drain_through, pending_settled) VALUES ('offline', 8, 0, 8)")
            .await
            .unwrap();
        compact(&tx, "local").await.unwrap();
        assert_eq!(held(&tx).await, [1, 2, 3, 4, 5, 6, 7, 8]);
        crate::acknowledgement::promote(&tx, "offline")
            .await
            .unwrap();
        crate::acknowledgement::promote(&tx, "peer").await.unwrap();
        tx.execute_unprepared(
            "UPDATE board_sync_peers SET received_through = 3 WHERE peer_id = 'peer'",
        )
        .await
        .unwrap();
        compact(&tx, "local").await.unwrap();
        assert_eq!(held(&tx).await, [1, 2, 3, 4, 5, 6, 7, 8]);
        crate::acknowledgement::promote(&tx, "peer").await.unwrap();
        compact(&tx, "local").await.unwrap();
        assert_eq!(held(&tx).await, [1, 2, 3, 4, 5, 6, 7, 8]);
        tx.execute_unprepared(
            "UPDATE board_sync_join_pins SET snapshot_after = 8 WHERE peer_id = 'pending'",
        )
        .await
        .unwrap();
        compact(&tx, "local").await.unwrap();
        // Every row below the floor and its author's frontier goes, current
        // values included: their fields are materialized. The two ticket
        // edits are causally ordered, so neither can change History. The row
        // at the frontier stays.
        assert_eq!(held(&tx).await, [8]);
        let cut = tx
            .query_one_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Sqlite,
                "SELECT physical_ms, logical FROM board_sync_reclaimed_cut WHERE mac_id = 'local'",
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cut.try_get::<i64>("", "physical_ms").unwrap(), 106);
        tx.commit().await.unwrap();
        let observation = crate::acknowledgement::observe(&db, "peer").await.unwrap();
        assert_eq!(observation.drain_through, 8);
        assert_eq!(observation.received_through, 3);
    }

    async fn held(db: &impl ConnectionTrait) -> Vec<i64> {
        crate::change_log::after(db, 0, i64::MAX)
            .await
            .unwrap()
            .into_iter()
            .map(|change| change.sequence)
            .collect()
    }

    /// A journal of `rows` ordinary changes. `local`, `member` and `gone`
    /// are Board Macs, and `gone` has departed.
    async fn departed_board(rows: i64) -> sea_orm::DatabaseConnection {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_sync_changes (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT, change_id TEXT, mac_id TEXT,
                physical_ms INTEGER, logical INTEGER, table_name TEXT, row_id TEXT, fields TEXT,
                row_json TEXT, seen_json TEXT, present INTEGER, author_json TEXT
             );
             CREATE TABLE board_macs (id TEXT PRIMARY KEY);
             CREATE TABLE board_mac_departures (target_mac_id TEXT PRIMARY KEY);
             CREATE TABLE board_sync_peers (peer_id TEXT PRIMARY KEY, received_through INTEGER);
             INSERT INTO board_macs VALUES ('local'), ('member'), ('gone');
             INSERT INTO board_mac_departures VALUES ('gone');",
        )
        .await
        .unwrap();
        crate::acknowledgement::install(&db).await.unwrap();
        crate::join_pin::install(&db).await.unwrap();
        install(&db).await.unwrap();
        for _ in 0..rows {
            append(&db, "worktracker_issue", "{}").await;
        }
        db
    }

    async fn append(db: &impl ConnectionTrait, table: &str, row: &str) {
        db.execute_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Sqlite,
            "INSERT INTO board_sync_changes(change_id, mac_id, physical_ms, logical, table_name,
                 row_id, fields, row_json, seen_json, present)
             VALUES (lower(hex(randomblob(16))), 'local', 1, 0, ?, 'row', '[]', ?, '{}', 1)",
            [table.into(), row.into()],
        ))
        .await
        .unwrap();
    }

    async fn depart_at(db: &impl ConnectionTrait, target: &str) {
        append(
            db,
            "board_mac_departures",
            &serde_json::json!({"target_mac_id": target}).to_string(),
        )
        .await;
    }

    async fn bound(db: &impl ConnectionTrait, mac: &str, retained: i64) {
        db.execute_unprepared(&format!(
            "INSERT INTO board_sync_peer_acks(peer_id, received_through, drain_through, retained_bound)
             VALUES ('{mac}', {retained}, 0, {retained})
             ON CONFLICT(peer_id) DO UPDATE SET retained_bound = excluded.retained_bound"
        ))
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_departed_macs_bound_stays_frozen_until_every_member_passes_its_departure() {
        let db = departed_board(3).await;
        depart_at(&db, "gone").await; // d = 4
        append(&db, "worktracker_issue", "{}").await;
        depart_at(&db, "gone").await; // a later copy does not move d
        bound(&db, "gone", 2).await;
        bound(&db, "member", 3).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(2));
        bound(&db, "member", 4).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(4));
        bound(&db, "member", 6).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(6));

        // A departed Mac this Mac never heard from holds everything.
        db.execute_unprepared("DELETE FROM board_sync_peer_acks WHERE peer_id = 'gone'")
            .await
            .unwrap();
        bound(&db, "member", 3).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), None);
        // The local Mac's own departure is not a barrier.
        db.execute_unprepared(
            "DELETE FROM board_mac_departures; DELETE FROM board_macs WHERE id = 'gone';
             INSERT INTO board_mac_departures VALUES ('local')",
        )
        .await
        .unwrap();
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(3));
    }

    #[tokio::test]
    async fn a_departure_without_an_envelope_waits_for_the_journal_head() {
        let db = departed_board(5).await;
        bound(&db, "gone", 2).await;
        bound(&db, "member", 4).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(2));
        bound(&db, "member", 5).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(5));
    }

    #[tokio::test]
    async fn peers_without_a_board_mac_row_count_as_members() {
        let db = departed_board(6).await;
        db.execute_unprepared(
            "DELETE FROM board_macs WHERE id <> 'local'; DELETE FROM board_mac_departures",
        )
        .await
        .unwrap();
        assert_eq!(super::read(&db, "local").await.unwrap(), None, "no member");
        db.execute_unprepared("INSERT INTO board_sync_peers VALUES ('harness', 6)")
            .await
            .unwrap();
        assert_eq!(super::read(&db, "local").await.unwrap(), None);
        bound(&db, "harness", 5).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(5));
        bound(&db, "acknowledged-only", 2).await;
        assert_eq!(super::read(&db, "local").await.unwrap(), Some(2));
    }

    #[tokio::test]
    async fn the_departure_position_is_read_through_its_index() {
        let db = departed_board(1).await;
        let plan = db
            .query_all_raw(sea_orm::Statement::from_sql_and_values(
                sea_orm::DbBackend::Sqlite,
                format!("EXPLAIN QUERY PLAN {}", super::floor_sql()),
                ["local".into()],
            ))
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("", "detail").unwrap())
            .collect::<Vec<_>>();
        assert!(
            plan.iter()
                .any(|step| step.contains("board_sync_changes_departure_target")),
            "{plan:#?}"
        );
    }
}

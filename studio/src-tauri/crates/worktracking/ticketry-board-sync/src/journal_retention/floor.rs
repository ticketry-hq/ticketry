//! The lowest local journal sequence every member and live join still needs.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

pub(crate) const ACTIVE_MEMBERS: &str = "SELECT id FROM board_macs
     UNION SELECT peer_id FROM board_sync_peers
     UNION SELECT peer_id FROM board_sync_peer_acks
     EXCEPT SELECT ?1
     EXCEPT SELECT target_mac_id FROM board_mac_departures
     EXCEPT SELECT peer_id FROM board_sync_join_pins
             WHERE lapsed = 1 AND NOT EXISTS (SELECT 1 FROM board_macs WHERE id = peer_id)";

/// Nothing is reclaimed when no active member exists or the floor is zero.
pub(super) async fn read(tx: &impl ConnectionTrait, local: &str) -> Result<Option<i64>, DbErr> {
    let floor = tx
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "WITH active(mac_id) AS ({ACTIVE_MEMBERS})
                 SELECT (SELECT MIN(bound) FROM (
                     SELECT COALESCE(acks.retained_bound, 0) AS bound
                     FROM active LEFT JOIN board_sync_peer_acks acks ON acks.peer_id = active.mac_id
                     UNION ALL
                     SELECT pin.snapshot_after FROM board_sync_join_pins pin
                     WHERE pin.lapsed = 0 AND NOT EXISTS (
                         SELECT 1 FROM board_mac_departures d WHERE d.target_mac_id = pin.peer_id
                     )
                 )) AS floor WHERE EXISTS (SELECT 1 FROM active)"
            ),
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

    use super::super::{compact, install, read_receipts};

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
        assert!(read_receipts(&tx).await.unwrap().is_empty());
        tx.execute_unprepared("INSERT INTO board_sync_peer_acks(peer_id, received_through, drain_through, pending_settled) VALUES ('offline', 8, 0, 8)")
            .await
            .unwrap();
        compact(&tx, "local").await.unwrap();
        assert!(read_receipts(&tx).await.unwrap().is_empty());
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
        assert!(read_receipts(&tx).await.unwrap().is_empty());
        crate::acknowledgement::promote(&tx, "peer").await.unwrap();
        compact(&tx, "local").await.unwrap();
        assert!(read_receipts(&tx).await.unwrap().is_empty());
        tx.execute_unprepared(
            "UPDATE board_sync_join_pins SET snapshot_after = 8 WHERE peer_id = 'pending'",
        )
        .await
        .unwrap();
        compact(&tx, "local").await.unwrap();
        let reclaimed: Vec<_> = read_receipts(&tx)
            .await
            .unwrap()
            .into_iter()
            .map(|receipt| receipt.id)
            .collect();
        assert_eq!(reclaimed, ["old-folder", "old-run", "old-worktree"]);
        tx.commit().await.unwrap();

        let retained = crate::change_log::after(&db, 0, i64::MAX)
            .await
            .unwrap()
            .into_iter()
            .map(|change| change.sequence)
            .collect::<Vec<_>>();
        assert_eq!(retained, [2, 5, 6, 7, 8]);
        let observation = crate::acknowledgement::observe(&db, "peer").await.unwrap();
        assert_eq!(observation.drain_through, 8);
        assert_eq!(observation.received_through, 3);
    }
}

//! Read the durable coordinates currently holding the board's journal.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

use crate::{
    join_enrollment,
    journal_retention::{ACTIVE_MEMBERS, DEPARTING},
};

#[derive(Debug, PartialEq, Eq)]
pub struct BoardJournalStatus {
    pub held_changes: i64,
    pub held_tombstones: i64,
    pub waiting_on: Vec<JournalWait>,
    pub join: Option<JoinProgress>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct JournalWait {
    pub mac_id: String,
    pub reason: JournalWaitReason,
}

#[derive(Debug, PartialEq, Eq)]
pub enum JournalWaitReason {
    NotAcknowledged,
    Draining,
    PendingJoin { joiner: String },
    Departing,
}

#[derive(Debug, PartialEq, Eq)]
pub struct JoinProgress {
    pub source_mac: String,
    pub completed: bool,
    pub lapsed: bool,
}

/// Read counts, waiting peers and enrollment from one committed database view.
pub async fn board_journal_status(db: &DatabaseConnection) -> Result<BoardJournalStatus, DbErr> {
    let tx = db.begin().await?;
    let local = ticketry_settings::local_board_mac_id(&tx)
        .await?
        .ok_or_else(|| DbErr::Custom("Board capture is unavailable".into()))?;
    let counts = tx
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS held_changes,
                COUNT(CASE WHEN table_name = 'worktracker_issue' AND present = 0 THEN 1 END)
                    AS held_tombstones
         FROM board_sync_changes",
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("Board journal counts are unavailable".into()))?;
    let mut waiting_on = Vec::new();
    for row in tx
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "WITH active(mac_id) AS ({ACTIVE_MEMBERS})
             SELECT mac_id, COALESCE(pending_settled > retained_bound AND
                        pending_drain > COALESCE(p.received_through, 0), 0) AS draining
             FROM active LEFT JOIN board_sync_peer_acks a ON a.peer_id = active.mac_id
             LEFT JOIN board_sync_peers p ON p.peer_id = active.mac_id
             WHERE COALESCE(retained_bound, 0) <
                   COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'board_sync_changes'), 0)
             ORDER BY mac_id"
            ),
            [local.as_str().into()],
        ))
        .await?
    {
        waiting_on.push(JournalWait {
            mac_id: row.try_get("", "mac_id")?,
            reason: if row.try_get("", "draining")? {
                JournalWaitReason::Draining
            } else {
                JournalWaitReason::NotAcknowledged
            },
        });
    }
    // A removed Mac keeps its frozen bound until the removal has reached
    // every active member and this Mac has drained them past it.
    for row in tx
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "WITH active(mac_id) AS ({ACTIVE_MEMBERS}), departing(mac_id, bound) AS ({DEPARTING})
                 SELECT mac_id FROM departing ORDER BY mac_id"
            ),
            [local.as_str().into()],
        ))
        .await?
    {
        waiting_on.push(JournalWait {
            mac_id: row.try_get("", "mac_id")?,
            reason: JournalWaitReason::Departing,
        });
    }
    for row in tx
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT peer_id FROM board_sync_join_pins pin
         WHERE lapsed = 0 AND NOT EXISTS (
             SELECT 1 FROM board_mac_departures d WHERE d.target_mac_id = pin.peer_id
         ) ORDER BY peer_id",
        ))
        .await?
    {
        let joiner: String = row.try_get("", "peer_id")?;
        waiting_on.push(JournalWait {
            mac_id: local.clone(),
            reason: JournalWaitReason::PendingJoin { joiner },
        });
    }
    let join = join_enrollment::read(&tx).await?.map(|join| JoinProgress {
        source_mac: join.provenance.source_mac,
        completed: join.completed,
        lapsed: join.lapsed,
    });
    let status = BoardJournalStatus {
        held_changes: counts.try_get("", "held_changes")?,
        held_tombstones: counts.try_get("", "held_tombstones")?,
        waiting_on,
        join,
    };
    tx.commit().await?;
    Ok(status)
}

//! Bounded reclamation of journal rows every member and live join has applied.
//!
//! A row below the floor (see `floor`) and strictly below its author's
//! frontier is stable: every Mac that can still sync has applied it, and this
//! Mac holds everything they wrote before applying it. Reclaiming raises the
//! author's reclaimed cut, so a later change that contradicts it stops sync.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};

use crate::change_log::{decode, PROJECTION};

mod field_stamps;
mod floor;
mod history_inputs;
mod replay;

pub(crate) use floor::{ACTIVE_MEMBERS, DEPARTING};
pub(crate) use replay::{
    admit_change, read_receipts, restore_receipts, validate_receipts, ReplayReceipt,
};

/// Rows examined per round. A held row still moves the scan position.
const SCAN_LIMIT: u64 = 512;
/// Rows deleted per round, so a backlog drains over several rounds.
const DELETE_LIMIT: usize = 256;

/// Ticket and design-file writes feed History. Each is released only as a
/// singleton episode (see `history_inputs`).
fn feeds_history(change: &crate::change::Change) -> bool {
    change.present
        && (change.table_name == "worktracker_issue"
            || change.table_name == crate::design_file_identity::TABLE)
}

pub(crate) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    replay::install(db).await?;
    floor::install(db).await?;
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_sync_retention_scan (
             singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
             after_sequence INTEGER NOT NULL CHECK(after_sequence >= 0)
         );
         DROP INDEX IF EXISTS board_sync_preferences_successor;
         DROP INDEX IF EXISTS board_sync_reclamation_successor",
    )
    .await?;
    Ok(())
}

pub(crate) async fn compact(tx: &DatabaseTransaction, local: &str) -> Result<(), DbErr> {
    let Some(floor) = floor::read(tx, local).await? else {
        return Ok(());
    };
    let after: i64 = tx
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COALESCE((SELECT after_sequence FROM board_sync_retention_scan
                              WHERE singleton = 1), 0) AS after_sequence",
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("board retention scan unavailable".into()))?
        .try_get("", "after_sequence")?;
    let rows = tx
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "SELECT {PROJECTION} FROM board_sync_changes c
                 WHERE c.sequence > ? AND c.sequence <= ?
                   AND c.table_name <> 'board_mac_departures'
                   AND (c.physical_ms, c.logical) < (
                       SELECT f.physical_ms, f.logical FROM board_sync_frontier f
                       WHERE f.mac_id = c.mac_id
                   )
                 ORDER BY c.sequence LIMIT {SCAN_LIMIT}"
            ),
            [after.into(), floor.into()],
        ))
        .await?;
    let returned = rows.len();
    let mut position = 0;
    let mut deleted = 0;
    let mut writes = history_inputs::Rows::default();
    let mut released = field_stamps::Released::new();
    for stored in rows {
        if deleted == DELETE_LIMIT {
            break;
        }
        let change = decode(stored)?;
        // A held row still moves the scan position.
        position = change.sequence;
        if feeds_history(&change) && !writes.releasable(tx, &change).await? {
            continue;
        }
        reclaim(tx, &change).await?;
        writes.released(&change);
        released.insert(
            (change.table_name.clone(), change.row_id.clone()),
            change.row.clone(),
        );
        deleted += 1;
    }
    field_stamps::prune(tx, released).await?;
    if deleted < DELETE_LIMIT && (returned as u64) < SCAN_LIMIT {
        position = 0;
    }
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_sync_retention_scan(singleton, after_sequence) VALUES (1, ?)
         ON CONFLICT(singleton) DO UPDATE SET after_sequence = excluded.after_sequence",
        [position.into()],
    ))
    .await?;
    Ok(())
}

async fn reclaim(tx: &DatabaseTransaction, change: &crate::change::Change) -> Result<(), DbErr> {
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_sync_reclaimed_cut(mac_id, physical_ms, logical) VALUES (?, ?, ?)
         ON CONFLICT(mac_id) DO UPDATE SET physical_ms = excluded.physical_ms, logical = excluded.logical
         WHERE (excluded.physical_ms, excluded.logical) > (physical_ms, logical)",
        [
            change.mac_id.as_str().into(),
            change.physical_ms.into(),
            change.logical.into(),
        ],
    ))
    .await?;
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "DELETE FROM board_sync_changes WHERE sequence = ?",
        [change.sequence.into()],
    ))
    .await?;
    Ok(())
}

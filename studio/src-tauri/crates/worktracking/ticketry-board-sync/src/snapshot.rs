//! An initial join takes one consistent snapshot of shared rows and their
//! causal state. Machine-local columns and the source database never travel.

use std::collections::BTreeMap;

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr,
    SqliteTransactionMode, Statement, TransactionOptions, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{change::Change, classification::TABLES};

/// The board data exchanged during an authenticated join. Number grants and
/// the receiver's backup are owned by Work Management.
#[derive(Debug, Serialize, Deserialize)]
pub struct JoinSnapshot {
    pub(crate) protocol: u32,
    pub(crate) migrations: Vec<String>,
    pub(crate) source_mac: String,
    pub(crate) recipient_mac: String,
    #[serde(default)]
    pub(crate) offer_generation: String,
    pub(crate) through: i64,
    pub(crate) clock: [i64; 2],
    pub(crate) rows: BTreeMap<String, Vec<Value>>,
    pub(crate) journal: Vec<Change>,
    pub(crate) replay_receipts: Vec<crate::journal_retention::ReplayReceipt>,
    pub(crate) frontier: BTreeMap<String, [i64; 2]>,
    pub(crate) reclaimed_cut: BTreeMap<String, [i64; 2]>,
    pub(crate) stamps: Vec<SnapshotStamp>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SnapshotStamp {
    pub table: String,
    pub row: String,
    pub field: String,
    pub mac: String,
    pub physical: i64,
    pub logical: i64,
}

/// Read an already shared board for the join protocol. Authorization of the
/// join request belongs to the owner of the authenticated link.
pub async fn snapshot_for_join(
    database: &DatabaseConnection,
    authenticated_recipient: &str,
) -> Result<JoinSnapshot, DbErr> {
    // Reserve the writer so compaction cannot overtake the snapshot cursor.
    // If a read fails, the unoffered snapshot leaves no new pin behind.
    let tx = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    let snapshot = snapshot_for_join_in(&tx, authenticated_recipient).await?;
    tx.commit().await?;
    Ok(snapshot)
}

/// Snapshot a shared board and pin its journal in the caller's reserved
/// write transaction. The caller commits the associated number grant.
pub async fn snapshot_for_join_in(
    tx: &DatabaseTransaction,
    authenticated_recipient: &str,
) -> Result<JoinSnapshot, DbErr> {
    let source_mac = ticketry_settings::local_board_mac_id(tx)
        .await?
        .ok_or_else(|| DbErr::Custom("Board sharing is off".into()))?;
    crate::membership::require_active(tx, &source_mac, authenticated_recipient).await?;
    crate::number_authority::require_capture(tx, &source_mac).await?;
    crate::classification::verify(tx).await?;
    let offer_generation = crate::join_pin::reserve(tx, &source_mac, authenticated_recipient).await?;

    let mut rows = BTreeMap::new();
    for table in TABLES.values().filter(|table| !table.identity.is_empty()) {
        let name = table.name;
        let projection = table
            .fields
            .keys()
            .map(|field| crate::workspace_tabs::project_column("record", field))
            .collect::<Vec<_>>()
            .join(", ");
        let order = table
            .identity
            .iter()
            .map(|field| format!("record.\"{field}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let filter = table.snapshot_filter("record");
        let statement = format!(
            "SELECT json_object({projection}) AS row FROM \"{name}\" record
            WHERE {filter} ORDER BY {order}"
        );
        let projected = tx
            .query_all_raw(sql(statement))
            .await?
            .into_iter()
            .map(|row| {
                let raw: String = row.try_get("", "row")?;
                serde_json::from_str(&raw).map_err(|error| DbErr::Custom(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        rows.insert(name.to_owned(), projected);
    }
    let journal = tx
        .query_all_raw(sql(format!(
            "SELECT {} FROM board_sync_changes ORDER BY sequence",
            crate::change_log::PROJECTION
        )))
        .await?
        .into_iter()
        .map(crate::change_log::decode)
        .collect::<Result<Vec<_>, _>>()?;
    let through = tx.query_one_raw(sql("SELECT COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'board_sync_changes'),0) AS cursor"))
        .await?.ok_or_else(|| DbErr::Custom("No board cursor".into()))?.try_get("", "cursor")?;
    let frontier = read_stamps(tx, "board_sync_frontier").await?;
    let reclaimed_cut = read_stamps(tx, "board_sync_reclaimed_cut").await?;
    let stamps = tx.query_all_raw(sql("SELECT table_name, row_id, field, mac_id, physical_ms, logical FROM board_sync_field_stamps"))
        .await?.into_iter().map(|row| Ok(SnapshotStamp {
            table: row.try_get("", "table_name")?, row: row.try_get("", "row_id")?,
            field: row.try_get("", "field")?, mac: row.try_get("", "mac_id")?,
            physical: row.try_get("", "physical_ms")?, logical: row.try_get("", "logical")?,
        })).collect::<Result<_, DbErr>>()?;
    let migrations = crate::migration_ledger::applied(tx).await?;
    let replay_receipts = crate::journal_retention::read_receipts(tx).await?;
    let current = tx
        .query_one_raw(sql(
            "SELECT physical_ms, logical FROM board_sync_clock WHERE singleton = 1",
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("No board clock".into()))?;
    let clock = [
        current.try_get("", "physical_ms")?,
        current.try_get("", "logical")?,
    ];
    Ok(JoinSnapshot {
        protocol: crate::session::PROTOCOL,
        migrations,
        source_mac,
        recipient_mac: authenticated_recipient.to_owned(),
        offer_generation,
        through,
        clock,
        rows,
        journal,
        replay_receipts,
        frontier,
        reclaimed_cut,
        stamps,
    })
}

fn sql(statement: impl Into<String>) -> Statement {
    Statement::from_string(DbBackend::Sqlite, statement.into())
}

async fn read_stamps(
    tx: &DatabaseTransaction,
    table: &str,
) -> Result<BTreeMap<String, [i64; 2]>, DbErr> {
    tx.query_all_raw(sql(format!("SELECT mac_id, physical_ms, logical FROM {table}")))
        .await?
        .into_iter()
        .map(|row| {
            Ok((
                row.try_get("", "mac_id")?,
                [row.try_get("", "physical_ms")?, row.try_get("", "logical")?],
            ))
        })
        .collect()
}

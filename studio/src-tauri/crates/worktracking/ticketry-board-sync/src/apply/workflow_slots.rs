//! Causal removal of transition edges and launch binding slots.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};
use ticketry_runs::StatusEventRepository;

use super::{classified_write, field_merge, workflow_policy, ApplyPermit};
use crate::{
    change::Change,
    change_log::{decode, PROJECTION},
    classification::Table,
};

pub(super) async fn apply(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    table: &Table,
    change: &Change,
) -> Result<(), DbErr> {
    let tx = permit.transaction();
    let deletes = journal(tx, change, false).await?;
    let observed_by_delete = |edit: &Change| deletes.iter().any(|delete| delete.observes(edit));
    let before = policy(tx, table, change).await?;
    if change.present {
        if observed_by_delete(change) {
            return Ok(());
        }
        if before.is_none() {
            if let Some(delete) = deletes.iter().find(|delete| !change.observes(delete)) {
                restore(permit, table, delete).await?;
            }
        }
        field_merge::apply_fields(permit, events, table, change).await?;
    } else if before.is_some() {
        let edits = journal(tx, change, true).await?;
        if edits
            .iter()
            .any(|edit| !change.observes(edit) && !observed_by_delete(edit))
        {
            return Ok(());
        }
        tx.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!("DELETE FROM \"{}\" WHERE board_sync_id = ?", table.name),
            [change.row_id.as_str().into()],
        ))
        .await?;
    }
    if policy(tx, table, change).await? != before {
        workflow_policy::advance(
            tx,
            change.row["issue_type_id"]
                .as_str()
                .expect("validated issue type"),
        )
        .await?;
    }
    Ok(())
}

async fn journal(
    tx: &DatabaseTransaction,
    change: &Change,
    present: bool,
) -> Result<Vec<Change>, DbErr> {
    tx.query_all_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        format!(
            "SELECT {PROJECTION} FROM board_sync_changes
             WHERE table_name = ? AND row_id = ? AND present = ?
             ORDER BY physical_ms DESC, logical DESC, mac_id DESC"
        ),
        [
            change.table_name.as_str().into(),
            change.row_id.as_str().into(),
            present.into(),
        ],
    ))
    .await?
    .into_iter()
    .map(decode)
    .collect()
}

async fn restore(permit: &ApplyPermit<'_>, table: &Table, delete: &Change) -> Result<(), DbErr> {
    let mut row = delete.row.clone();
    // The tombstone carries the deleted row. A field may also have a winner
    // that the tombstone's author had not received, including across two
    // concurrent removals. Recover those values from their retained edits.
    let edits = permit
        .transaction()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT s.field, c.row_json FROM board_sync_field_stamps s
         JOIN board_sync_changes c USING (table_name, row_id, mac_id, physical_ms, logical)
         WHERE s.table_name = ? AND s.row_id = ? AND c.present = 1",
            [table.name.into(), delete.row_id.as_str().into()],
        ))
        .await?;
    for edit in edits {
        let field: String = edit.try_get("", "field")?;
        let authored: String = edit.try_get("", "row_json")?;
        let authored: serde_json::Value =
            serde_json::from_str(&authored).map_err(|error| DbErr::Custom(error.to_string()))?;
        row[&field] = authored[&field].clone();
    }
    classified_write::insert_snapshot_row(permit, table, &row).await
}

async fn policy(
    tx: &DatabaseTransaction,
    table: &Table,
    change: &Change,
) -> Result<Option<String>, DbErr> {
    let fields = table
        .mutable_fields()
        .filter(|field| !matches!(*field, "created_at" | "updated_at"))
        .map(|field| format!("\"{field}\""))
        .collect::<Vec<_>>()
        .join(", ");
    tx.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        format!(
            "SELECT json_array({fields}) AS policy FROM \"{}\" WHERE board_sync_id = ?",
            table.name
        ),
        [change.row_id.as_str().into()],
    ))
    .await?
    .map(|row| row.try_get("", "policy"))
    .transpose()
}

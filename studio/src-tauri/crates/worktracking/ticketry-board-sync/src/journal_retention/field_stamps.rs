//! Field stamps of a row that is gone and has no envelope left.
//!
//! A later write to such a row can only be concurrent with the reclaimed
//! delete, and the reclaimed cut refuses it, so its stamps decide nothing.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement, Value};
use serde_json::Value as Json;

use crate::classification::TABLES;

/// One released row's identity, keyed by its table and journal row id.
pub(super) type Released = BTreeMap<(String, String), Json>;

pub(super) async fn prune(db: &impl ConnectionTrait, released: Released) -> Result<(), DbErr> {
    for ((table_name, row_id), row) in released {
        let Some(table) = TABLES.get(table_name.as_str()) else {
            continue;
        };
        let Some(identity) = table
            .identity
            .iter()
            .map(|key| parameter(&row[*key]))
            .collect::<Option<Vec<Value>>>()
        else {
            continue;
        };
        let held = db
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM board_sync_changes WHERE table_name = ? AND row_id = ? LIMIT 1",
                [table_name.as_str().into(), row_id.as_str().into()],
            ))
            .await?
            .is_some();
        if held {
            continue;
        }
        let conditions = table
            .identity
            .iter()
            .map(|key| format!("\"{key}\" = ?"))
            .collect::<Vec<_>>()
            .join(" AND ");
        let exists = db
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                format!("SELECT 1 FROM \"{}\" WHERE {conditions}", table.name),
                identity,
            ))
            .await?
            .is_some();
        if exists {
            continue;
        }
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "DELETE FROM board_sync_field_stamps WHERE table_name = ? AND row_id = ?",
            [table_name.as_str().into(), row_id.as_str().into()],
        ))
        .await?;
    }
    Ok(())
}

/// A stored identity value, or `None` when the envelope cannot name its row.
fn parameter(value: &Json) -> Option<Value> {
    match value {
        Json::String(value) => Some(value.clone().into()),
        Json::Number(value) => value.as_i64().map(Into::into),
        _ => None,
    }
}

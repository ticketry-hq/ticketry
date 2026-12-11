//! Recover board-owned rows removed by a physical ticket deletion.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde_json::Value;

use super::{classified_write, ApplyPermit};
use crate::{
    change::Change,
    classification::{Table, TABLES},
};

const KEY: &str = "_retained";
const OWNED: &[(&str, &str)] = &[
    ("worktracker_attachment", "issue_id"),
    ("worktracker_issue_labels", "issue_id"),
    ("worktracker_modulepresentation", "module_id"),
    ("worktracker_sprint_suggestion", "issue_id"),
    ("worktracker_ticket_history", "issue_id"),
];

pub(super) fn affected_issues(change: &Change) -> Vec<&str> {
    if change.table_name == "worktracker_issue" && change.present {
        return vec![change.row_id.as_str()];
    }
    let fields = if change.table_name == "worktracker_issue_blocked_by" {
        vec!["from_issue_id", "to_issue_id"]
    } else if change.table_name == crate::design_file_identity::TABLE {
        vec!["task_id"]
    } else {
        OWNED
            .iter()
            .find(|(table, _)| *table == change.table_name)
            .map(|(_, owner)| vec![*owner])
            .unwrap_or_default()
    };
    fields
        .into_iter()
        .filter_map(|field| change.row[field].as_str())
        .collect()
}

/// Each nested row has the same field allowlist as its ordinary wire envelope.
pub(crate) fn capture_sql(parent: &str) -> String {
    let retained = OWNED
        .iter()
        .map(|(name, owner)| {
            let table = &TABLES[name];
            let filter = if table.holds_attachments() {
                table.capture_row_filter("child")
            } else {
                "1".into()
            };
            let fields = table
                .fields
                .keys()
                .map(|field| format!("'{field}', child.\"{field}\""))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "'{name}', (SELECT json_group_array(json_object({fields}))
                  FROM \"{name}\" child WHERE child.\"{owner}\" = {parent}.id AND ({filter}))"
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(", '{KEY}', json_object({retained})")
}

pub(super) fn valid(change: &Change) -> bool {
    let Some(objects) = change.row[KEY].as_object() else {
        return false;
    };
    objects.len() == OWNED.len()
        && OWNED.iter().all(|(name, owner)| {
            objects
                .get(*name)
                .and_then(Value::as_array)
                .is_some_and(|rows| {
                    rows.iter().all(|row| {
                        row[*owner].as_str() == Some(change.row_id.as_str())
                            && (*name != "worktracker_ticket_history"
                                || row["project_id"] == change.row["project_id"])
                            && valid_row(&TABLES[name], row)
                    })
                })
        })
}

fn valid_row(table: &Table, row: &Value) -> bool {
    row.as_object().is_some_and(|fields| {
        fields.len() == table.fields.len()
            && fields
                .iter()
                .all(|(field, value)| table.valid_value(field, value))
    }) && table
        .identity
        .iter()
        .map(|field| row[*field].as_str())
        .collect::<Option<Vec<_>>>()
        .is_some_and(|ids| table.valid_identity(&ids, row))
}

pub(super) fn is_key(field: &str) -> bool {
    field == KEY
}

pub(super) async fn restore(permit: &ApplyPermit<'_>, delete: &Change) -> Result<(), DbErr> {
    for (name, _) in OWNED {
        let table = &TABLES[name];
        let rows = delete.row[KEY][*name]
            .as_array()
            .ok_or_else(|| DbErr::Custom("ticket tombstone omits its owned rows".into()))?;
        for row in rows {
            let conditions = table
                .identity
                .iter()
                .map(|key| format!("\"{key}\" = ?"))
                .collect::<Vec<_>>()
                .join(" AND ");
            let exists = permit
                .transaction()
                .query_one_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    format!("SELECT 1 FROM \"{name}\" WHERE {conditions}"),
                    table.identity.iter().map(|key| {
                        row[*key]
                            .as_str()
                            .expect("validated nested identity")
                            .into()
                    }),
                ))
                .await?
                .is_some();
            if !exists {
                if table.is_link() {
                    let identity = table
                        .identity
                        .iter()
                        .map(|key| {
                            row[*key]
                                .as_str()
                                .expect("validated restored identity")
                                .into()
                        })
                        .collect::<Vec<_>>();
                    classified_write::validate_link(permit.transaction(), name, &identity).await?;
                }
                classified_write::insert_snapshot_row(permit, table, row).await?;
            }
        }
    }
    Ok(())
}

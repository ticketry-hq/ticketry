//! The only generic board-model write path is inside authenticated apply.
//! All SQL identifiers and local insert defaults come from owned declarations.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement, Value};
use serde_json::Value as Json;

use crate::{apply::ApplyPermit, change::Change, classification::Table};

pub(super) async fn write(
    permit: &ApplyPermit<'_>,
    table: &Table,
    change: &Change,
    winning: &[&str],
) -> Result<bool, DbErr> {
    let transaction = permit.transaction();
    let table_name = table.name;
    let conditions = table
        .identity
        .iter()
        .map(|key| format!("\"{key}\" = ?"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let identity: Vec<Value> = table
        .identity
        .iter()
        .map(|key| parameter(&change.row[*key]))
        .collect();
    let exists = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!("SELECT 1 FROM \"{table_name}\" WHERE {conditions}"),
            identity.clone(),
        ))
        .await?
        .is_some();
    let project_slug =
        if table_name == "worktracker_project" && (!exists || winning.contains(&"slug")) {
            crate::catalog_collision::project_slug(permit, change).await?
        } else {
            None
        };
    let encode_field = |field: &str| {
        if field == "workspace_tab_order" && change.row.get(field).is_none() {
            return "[]".into();
        }
        if field == "slug" {
            if let Some(slug) = &project_slug {
                return slug.clone().into();
            }
        }
        parameter(&change.row[field])
    };
    if table.is_link() {
        if !change.present && exists {
            transaction
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    format!("DELETE FROM \"{table_name}\" WHERE {conditions}"),
                    identity,
                ))
                .await?;
            return Ok(true);
        }
        if exists || !change.present {
            return Ok(false);
        }
        validate_link(transaction, table_name, &identity).await?;
    }
    if exists {
        if table_name == "worktracker_issue" {
            let row = transaction
                .query_one_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "SELECT project_id FROM worktracker_issue WHERE id = ?",
                    identity.clone(),
                ))
                .await?
                .ok_or_else(|| DbErr::Custom("ticket is absent".into()))?;
            let project: String = row.try_get("", "project_id")?;
            if change.row["project_id"].as_str() != Some(project.as_str()) {
                return Err(DbErr::Custom(
                    "board change cannot move a ticket between projects".into(),
                ));
            }
        }
        let mut assignments = Vec::new();
        let mut values = Vec::new();
        for field in winning {
            assignments.push(format!("\"{field}\" = ?"));
            values.push(encode_field(field));
        }
        values.extend(identity);
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                format!(
                    "UPDATE \"{table_name}\" SET {} WHERE {conditions}",
                    assignments.join(", ")
                ),
                values,
            ))
            .await?;
    } else {
        insert(permit, table, encode_field).await?;
    }
    Ok(!exists)
}

pub(super) async fn insert_snapshot_row(
    permit: &ApplyPermit<'_>,
    table: &Table,
    row: &Json,
) -> Result<(), DbErr> {
    insert(permit, table, |field| parameter(&row[field])).await
}

async fn insert(
    permit: &ApplyPermit<'_>,
    table: &Table,
    encode: impl Fn(&str) -> Value,
) -> Result<(), DbErr> {
    let mut columns = Vec::new();
    let mut values = Vec::new();
    for field in table.fields.keys() {
        columns.push(format!("\"{field}\""));
        values.push(encode(field));
    }
    for (field, value) in insert_defaults(table, &encode) {
        columns.push(format!("\"{field}\""));
        values.push(value);
    }
    permit
        .transaction()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "INSERT INTO \"{}\" ({}) VALUES ({})",
                table.name,
                columns.join(", "),
                vec!["?"; values.len()].join(", ")
            ),
            values,
        ))
        .await?;
    Ok(())
}

pub(super) async fn validate_link(
    transaction: &sea_orm::DatabaseTransaction,
    table: &str,
    identity: &[Value],
) -> Result<(), DbErr> {
    let scope = match table {
        "worktracker_issue_blocked_by" => {
            "SELECT 1 FROM worktracker_issue a JOIN worktracker_issue b ON a.project_id = b.project_id
             WHERE a.id = ? AND b.id = ? AND a.id <> b.id AND a.type = 'task' AND b.type = 'task'"
        }
        "worktracker_issue_labels" => {
            "SELECT 1 FROM worktracker_issue a JOIN worktracker_label b ON a.project_id = b.project_id
             WHERE a.id = ? AND b.id = ? AND a.type = 'task'"
        }
        _ => return Ok(()),
    };
    let in_scope = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            scope,
            identity.to_vec(),
        ))
        .await?
        .is_some();
    if !in_scope {
        return Err(DbErr::Custom(
            "board link endpoints are outside their project scope".into(),
        ));
    }
    // Opposite blocker edges can have been validated on separate boards.
    // Their natural keys merge independently. Before a subsequent edge edit,
    // cyclic tasks still wait on the scheduler's predecessor checks.
    Ok(())
}

fn insert_defaults(table: &Table, encode: &impl Fn(&str) -> Value) -> Vec<(&'static str, Value)> {
    if table.holds_attachments() {
        let Value::String(Some(digest)) = encode("content_digest") else {
            unreachable!("validated attachment digest");
        };
        return vec![("file", crate::BoardBlobStore::media_path(&digest).into())];
    }
    match table.name {
        "worktracker_project" => vec![
            ("seq_counter", 0_i64.into()),
            ("state_revision", 0_i64.into()),
        ],
        "worktracker_issue" => vec![("state_revision", 0_i64.into())],
        "worktracker_issuetype" => vec![("workflow_revision", 1_i64.into())],
        "worktracker_provider" => vec![("activated", false.into())],
        _ => Vec::new(),
    }
}

fn parameter(value: &Json) -> Value {
    match value {
        Json::String(value) => value.clone().into(),
        Json::Number(value) => value.as_i64().expect("validated board integer").into(),
        Json::Null => Option::<String>::None.into(),
        _ => unreachable!("validated board field"),
    }
}

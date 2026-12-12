//! Merge one received row field by field: each field carries its own stamp,
//! and only the fields whose stamp beats the stored one are written.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use ticketry_runs::StatusEventRepository;

use super::{classified_write, ApplyPermit};
use crate::{change::Change, classification::Table};

pub(super) async fn apply_fields(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    table: &Table,
    change: &Change,
) -> Result<(), DbErr> {
    let transaction = permit.transaction();
    let mut winning = Vec::new();
    for field in &change.fields {
        if table.name == "worktracker_issuetype" && field == "workflow_revision" {
            continue;
        }
        let previous = transaction.query_one_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
            "SELECT physical_ms, logical, mac_id FROM board_sync_field_stamps WHERE table_name = ? AND row_id = ? AND field = ?",
            [table.name.into(), change.row_id.clone().into(), field.clone().into()],
        )).await?;
        let wins = if let Some(previous) = previous {
            let mac: String = previous.try_get("", "mac_id")?;
            change.stamp()
                > (
                    previous.try_get("", "physical_ms")?,
                    previous.try_get("", "logical")?,
                    mac.as_str(),
                )
        } else {
            true
        };
        if wins {
            winning.push(field.as_str());
        }
    }
    let sprint_start = crate::sprint_start::settle(permit, change).await?;
    if let Some(displaced) = &sprint_start.displaced {
        super::domain_facts::sprint(permit, events, displaced, false, &["status"]).await?;
    }
    if !winning.is_empty() {
        if table.name == crate::design_file_identity::TABLE && winning.contains(&"content_digest") {
            crate::expire_design_files::retain_replaced_design_file(
                transaction,
                &change.row_id,
                change.row["content_digest"].as_str(),
            )
            .await?;
        }
        let row_for_write = sprint_start.row_for_write(change);
        let inserted = classified_write::write(permit, table, &row_for_write, &winning).await?;
        if table.name == "worktracker_issue" {
            crate::apply_work_item::publish_merged(
                permit,
                events,
                &change.row_id,
                inserted,
                &winning,
            )
            .await?;
        } else if inserted && table.holds_attachments() {
            crate::apply_attachments::publish(
                transaction,
                events,
                change.row["issue_id"]
                    .as_str()
                    .expect("validated attachment ticket"),
            )
            .await?;
        } else if inserted
            && matches!(
                table.name,
                "worktracker_issue_blocked_by" | "worktracker_issue_labels"
            )
        {
            let field = if table.name == "worktracker_issue_blocked_by" {
                "from_issue_id"
            } else {
                "issue_id"
            };
            let source = change.row[field].as_str().expect("validated link endpoint");
            crate::apply_work_item::publish(permit, events, source, false).await?;
        } else if table.name == "worktracker_state" {
            super::domain_facts::workflow_state(permit, events, &change.row_id, inserted, &winning)
                .await?;
        } else if table.name == "worktracker_sprint" {
            super::domain_facts::sprint(permit, events, &change.row_id, inserted, &winning).await?;
        }
        for field in winning {
            transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
                "INSERT INTO board_sync_field_stamps(table_name, row_id, field, physical_ms, logical, mac_id) VALUES (?, ?, ?, ?, ?, ?)
                ON CONFLICT(table_name, row_id, field) DO UPDATE SET physical_ms = excluded.physical_ms, logical = excluded.logical, mac_id = excluded.mac_id",
                [table.name.into(), change.row_id.clone().into(), field.into(), change.physical_ms.into(), change.logical.into(), change.mac_id.clone().into()],
            )).await?;
        }
    }
    Ok(())
}

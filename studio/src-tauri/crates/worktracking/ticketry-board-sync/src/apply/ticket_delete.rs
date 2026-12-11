//! Causal delete-versus-edit settlement for Work Items.

use std::collections::BTreeSet;

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement, prelude::DateTimeUtc};
use serde_json::json;
use ticketry_entities::TicketHistoryEntry;
use ticketry_runs::StatusEventRepository;

use super::{ApplyPermit, classified_write, ticket_contents};
use crate::{
    change::Change,
    change_log::{PROJECTION, decode},
    classification::TABLES,
};

pub(crate) async fn apply(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    deleted: &Change,
) -> Result<Vec<TicketHistoryEntry>, DbErr> {
    let edits = permit
        .transaction()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "WITH RECURSIVE descendants(id) AS (
                    SELECT ? UNION
                    SELECT child.id FROM worktracker_issue child
                    JOIN descendants ON child.parent_id = descendants.id
                 )
                 SELECT {PROJECTION} FROM board_sync_changes
                 WHERE (table_name = 'worktracker_issue' AND present = 1
                       AND row_id IN (SELECT id FROM descendants))
                    OR (table_name IN ('worktracker_attachment', 'worktracker_issue_labels', 'worktracker_ticket_history', 'worktracker_sprint_suggestion')
                       AND json_extract(row_json, '$.issue_id') IN (SELECT id FROM descendants))
                    OR (table_name = 'worktracker_issue_blocked_by' AND (
                        json_extract(row_json, '$.from_issue_id') IN (SELECT id FROM descendants)
                        OR json_extract(row_json, '$.to_issue_id') IN (SELECT id FROM descendants)
                    ))
                    OR (table_name = 'board_design_file'
                       AND json_extract(row_json, '$.task_id') IN (SELECT id FROM descendants))
                    OR (table_name = 'worktracker_modulepresentation'
                       AND json_extract(row_json, '$.module_id') IN (SELECT id FROM descendants))"
            ),
            [deleted.row_id.clone().into()],
        ))
        .await?;
    let mut settlements = Vec::new();
    for edit in edits.into_iter().map(decode) {
        let edit = edit?;
        if concurrent(deleted, &edit) {
            settlements.push(kept(deleted, &edit)?);
        }
    }
    if settlements.is_empty() {
        crate::apply_work_item::delete(permit, events, deleted).await?;
    }
    Ok(settlements)
}

/// Returns whether a ticket edit was already observed by its effective delete.
/// An unseen child creation can restore a deleted parent before its own insert.
pub(crate) async fn before_edit(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    issue_id: &str,
    edit: &Change,
) -> Result<(bool, Vec<TicketHistoryEntry>), DbErr> {
    let mut settlements = Vec::new();
    let mut missing_ancestors = Vec::new();
    let mut visited = BTreeSet::new();
    let mut target = Some(issue_id.to_owned());
    while let Some(id) = target {
        let direct = id == issue_id;
        if !visited.insert(id.clone()) {
            return Err(DbErr::Custom(
                "received ticket hierarchy has a cycle".into(),
            ));
        }
        let stored = parent_if_present(permit, &id).await?;
        let tombstones = deletes(permit, &id).await?;
        target = if direct && edit.table_name == "worktracker_issue" {
            edit.row["parent_id"].as_str().map(str::to_owned)
        } else {
            stored.as_ref().cloned().flatten()
        };
        if direct && tombstones.iter().any(|deleted| deleted.observes(edit)) {
            return Ok((true, Vec::new()));
        }
        let mut competing = tombstones
            .into_iter()
            .filter(|deleted| concurrent(deleted, edit));
        if let Some(first) = competing.next() {
            settlements.push(kept(&first, edit)?);
            for deleted in competing {
                settlements.push(kept(&deleted, edit)?);
            }
            if stored.is_none() {
                target = first.row["parent_id"].as_str().map(str::to_owned);
                missing_ancestors.push(first);
            }
        }
    }
    for deleted in missing_ancestors.iter().rev() {
        let mut restored = deleted.clone();
        restored.present = true;
        classified_write::write(permit, &TABLES["worktracker_issue"], &restored, &[]).await?;
        ticket_contents::restore(permit, deleted).await?;
        crate::apply_work_item::publish(permit, events, &restored.row_id, true).await?;
    }
    Ok((false, settlements))
}

fn concurrent(deleted: &Change, edit: &Change) -> bool {
    !deleted.observes(edit) && !edit.observes(deleted)
}

async fn parent_if_present(
    permit: &ApplyPermit<'_>,
    id: &str,
) -> Result<Option<Option<String>>, DbErr> {
    permit
        .transaction()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT parent_id FROM worktracker_issue WHERE id = ?",
            [id.into()],
        ))
        .await?
        .map(|row| row.try_get("", "parent_id"))
        .transpose()
}

async fn deletes(permit: &ApplyPermit<'_>, id: &str) -> Result<Vec<Change>, DbErr> {
    permit
        .transaction()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "SELECT {PROJECTION} FROM board_sync_changes
                 WHERE table_name = 'worktracker_issue' AND row_id = ? AND present = 0
                 ORDER BY physical_ms DESC, logical DESC, mac_id DESC"
            ),
            [id.into()],
        ))
        .await?
        .into_iter()
        .map(decode)
        .collect()
}

fn kept(deleted: &Change, edit: &Change) -> Result<TicketHistoryEntry, DbErr> {
    // Several unseen writes from the same captured author settle the same deletion.
    let key = json!(["ticket-kept", deleted.change_id, edit.mac_id, edit.author]);
    let date = DateTimeUtc::from_timestamp_millis(deleted.physical_ms)
        .ok_or_else(|| DbErr::Custom("invalid ticket delete time".into()))?;
    let id = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, key.to_string().as_bytes())
        .simple()
        .to_string();
    Ok(TicketHistoryEntry {
        id,
        issue_id: deleted.row_id.clone(),
        project_id: deleted.row["project_id"]
            .as_str()
            .ok_or_else(|| DbErr::Custom("ticket delete has no project".into()))?
            .to_owned(),
        kind: "settlement".into(),
        occurred_at: date.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        field: "delete".into(),
        winning_value: json!("Kept because of an unseen edit"),
        replaced_value: json!("Deleted"),
        winning_mac_id: Some(edit.mac_id.clone()),
        replaced_mac_id: Some(deleted.mac_id.clone()),
        winning_mac_name: edit.author.as_ref().map(|actor| actor.mac_name.clone()),
        replaced_mac_name: deleted.author.as_ref().map(|actor| actor.mac_name.clone()),
        winning_person_label: edit.author.as_ref().map(|actor| actor.person_name.clone()),
        replaced_person_label: deleted
            .author
            .as_ref()
            .map(|actor| actor.person_name.clone()),
    })
}

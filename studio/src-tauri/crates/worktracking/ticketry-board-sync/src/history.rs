//! Adopt authored state moves and project settlements from synced changes.

pub(crate) mod design_files;
mod settlements;

use sea_orm::{ActiveModelTrait, ColumnTrait, DbErr, EntityTrait, QueryFilter};
use serde_json::{json, Value};
use ticketry_entities::{
    TicketHistoryActiveModel, TicketHistoryColumn, TicketHistoryEntity, TicketHistoryEntry,
};
use ticketry_runs::{NewStatusEvent, StatusEventRepository};
use uuid::Uuid;

use crate::{apply::ApplyPermit, change::Change};

pub(crate) const TABLE_NAME: &str = "worktracker_ticket_history";
pub(crate) use settlements::{load_writes, AffectedFields, Write};

/// Keep metadata replication separate from user-facing settlements.
pub(crate) fn records_field(field: &str) -> bool {
    field != "updated_at"
}

/// Adopt an immutable state move once. Settlements come from the authored journal.
pub(crate) async fn adopt(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    change: &Change,
) -> Result<(), DbErr> {
    if !change.present {
        return Err(DbErr::Custom(
            "ticket history entries cannot be removed directly".into(),
        ));
    }
    let row = &change.row;
    if row["kind"] == "settlement" {
        // Old journal envelopes cannot revive a retired projection.
        return Ok(());
    }
    let entry = TicketHistoryEntry {
        id: change.row_id.clone(),
        issue_id: required(row, "issue_id")?,
        project_id: required(row, "project_id")?,
        kind: required(row, "kind")?,
        occurred_at: required(row, "occurred_at")?,
        field: required(row, "field")?,
        winning_value: parse(&required(row, "winning_value")?)?,
        replaced_value: parse(&required(row, "replaced_value")?)?,
        winning_mac_id: optional(row, "winning_mac_id"),
        replaced_mac_id: optional(row, "replaced_mac_id"),
        winning_mac_name: optional(row, "winning_mac_name"),
        replaced_mac_name: optional(row, "replaced_mac_name"),
        winning_person_label: optional(row, "winning_person_label"),
        replaced_person_label: optional(row, "replaced_person_label"),
    };
    if insert(permit, &entry).await? {
        publish(permit, events, &entry.issue_id, &entry.project_id).await?;
    }
    Ok(())
}

/// Recompute affected projections while remote apply suppresses capture.
pub(crate) async fn refresh_settlements(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    affected: AffectedFields,
) -> Result<(), DbErr> {
    let transaction = permit.transaction();
    for (issue, fields) in affected {
        if fields.is_empty()
            || ticketry_entities::issue::Entity::find_by_id(&issue)
                .one(transaction)
                .await?
                .is_none()
        {
            continue;
        }
        let projected = settlements::project(permit, &issue, &fields).await?;
        replace_projection(permit, events, &issue, fields, projected).await?;
    }
    Ok(())
}

async fn replace_projection(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    issue: &str,
    fields: std::collections::BTreeSet<String>,
    projected: Vec<TicketHistoryEntry>,
) -> Result<(), DbErr> {
    let transaction = permit.transaction();
    let existing = TicketHistoryEntity::find()
        .filter(TicketHistoryColumn::IssueId.eq(issue))
        .filter(TicketHistoryColumn::Kind.eq("settlement"))
        .filter(TicketHistoryColumn::Field.is_in(fields))
        .all(transaction)
        .await?;
    let mut project = None;
    for entry in existing {
        if !projected.iter().any(|candidate| candidate.id == entry.id) {
            TicketHistoryEntity::delete_by_id(entry.id)
                .exec(transaction)
                .await?;
            project = Some(entry.project_id);
        }
    }
    for entry in projected {
        if insert(permit, &entry).await? {
            project = Some(entry.project_id);
        }
    }
    if let Some(project) = project {
        publish(permit, events, issue, &project).await?;
    }
    Ok(())
}

pub(crate) async fn publish_kept(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    entry: &TicketHistoryEntry,
) -> Result<(), DbErr> {
    if insert(permit, entry).await? {
        publish(permit, events, &entry.issue_id, &entry.project_id).await?;
    }
    Ok(())
}

async fn insert(permit: &ApplyPermit<'_>, entry: &TicketHistoryEntry) -> Result<bool, DbErr> {
    let transaction = permit.transaction();
    if let Some(existing) = TicketHistoryEntity::find_by_id(&entry.id)
        .one(transaction)
        .await?
    {
        return if existing == *entry {
            Ok(false)
        } else {
            Err(DbErr::Custom(
                "ticket history identity has different content".into(),
            ))
        };
    }
    let active: TicketHistoryActiveModel = entry.clone().into();
    active.reset_all().insert(transaction).await?;
    Ok(true)
}

async fn publish(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    issue: &str,
    project: &str,
) -> Result<(), DbErr> {
    let event_id = Uuid::new_v4().simple().to_string();
    events
        .append(
            permit.transaction(),
            NewStatusEvent {
                event_id: &event_id,
                project_id: project,
                event_kind: "work_item.changed",
                payload_version: 1,
                subject_kind: "work_item",
                subject_id: issue,
                agent_run_id: None,
                automation_attempt_id: None,
                work_item_id: Some(issue),
                payload: &json!({
                    "workItemId": issue,
                    "projectId": project,
                    "historyChanged": true,
                    "membershipChanged": false,
                }),
            },
        )
        .await
        .map_err(|error| DbErr::Custom(error.to_string()))?;
    Ok(())
}

fn parse<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, DbErr> {
    serde_json::from_str(value)
        .map_err(|error| DbErr::Custom(format!("invalid history value: {error}")))
}

fn required(row: &Value, field: &str) -> Result<String, DbErr> {
    optional(row, field).ok_or_else(|| DbErr::Custom(format!("missing history {field}")))
}

fn optional(row: &Value, field: &str) -> Option<String> {
    row[field].as_str().map(str::to_owned)
}

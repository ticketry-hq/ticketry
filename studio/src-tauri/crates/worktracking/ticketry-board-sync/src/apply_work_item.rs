//! Refresh derived work-item revisions and publish the ordinary Studio status
//! fact in the same transaction as a received work-item write.

use sea_orm::{sea_query::Expr, ColumnTrait, DbErr, EntityTrait, ExprTrait, QueryFilter};
use serde_json::json;
use ticketry_entities::{design_document, issue, project};
use ticketry_runs::{NewStatusEvent, StatusEventRepository};

use crate::apply::ApplyPermit;

/// Received fields that can move a ticket into or out of a list Studio shows.
/// The authoring Mac's own facts claim a membership change for the same
/// writes: archive, state move, reparent, sprint change and reorder.
const MEMBERSHIP_FIELDS: [&str; 6] = [
    "is_archived",
    "state_id",
    "parent_id",
    "module_id",
    "sprint_id",
    "rank",
];

/// Publish a merged ticket write. `written` names the fields that won.
pub(crate) async fn publish_merged(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    row_id: &str,
    inserted: bool,
    written: &[&str],
) -> Result<(), DbErr> {
    let membership = inserted
        || written
            .iter()
            .any(|field| MEMBERSHIP_FIELDS.contains(field));
    publish_fact(permit, events, row_id, inserted, membership).await
}

pub(crate) async fn publish(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    row_id: &str,
    inserted: bool,
) -> Result<(), DbErr> {
    publish_fact(permit, events, row_id, inserted, inserted).await
}

async fn publish_fact(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    row_id: &str,
    inserted: bool,
    membership_changed: bool,
) -> Result<(), DbErr> {
    let transaction = permit.transaction();
    let row = issue::Entity::find_by_id(row_id)
        .one(transaction)
        .await?
        .ok_or_else(|| DbErr::Custom("received ticket is absent".into()))?;
    let mut update = project::Entity::update_many()
        .col_expr(
            project::Column::StateRevision,
            Expr::col(project::Column::StateRevision).add(1),
        )
        .filter(project::Column::Id.eq(&row.project_id));
    if let Some(ordinary) = row
        .sequence_id
        .as_i32()
        .filter(|number| *number < ticketry_entities::TICKET_NUMBER_OVERFLOW)
    {
        update = update.col_expr(
            project::Column::SeqCounter,
            Expr::cust_with_values("MAX(seq_counter, ?)", [ordinary]),
        );
    }
    let revision = update
        .exec_with_returning(transaction)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| DbErr::Custom("board change references a missing project".into()))?
        .state_revision;
    issue::Entity::update_many()
        .col_expr(issue::Column::StateRevision, Expr::val(revision))
        .filter(issue::Column::Id.eq(row_id))
        .exec(transaction)
        .await?;
    let payload = json!({
        "workItemId": row.id, "projectId": row.project_id,
        "changeKind": if inserted { "created" } else { "updated" },
        "membershipChanged": membership_changed, "revision": revision,
        "occurredAt": row.updated_at.and_utc().to_rfc3339(), "parentId": row.parent_id,
        "moduleId": row.module_id, "stateId": row.state_id, "isArchived": row.is_archived,
    });
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    events
        .append(
            transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id: &row.project_id,
                event_kind: "work_item.changed",
                payload_version: 1,
                subject_kind: "work_item",
                subject_id: &row.id,
                agent_run_id: None,
                automation_attempt_id: None,
                work_item_id: Some(&row.id),
                payload: &payload,
            },
        )
        .await
        .map_err(|error| DbErr::Custom(error.to_string()))?;
    Ok(())
}

/// Remember when this Mac received another Mac's state move, winning or not,
/// so the closed-ticket pass can end the runs this Mac owned at that moment
/// even after a later reopen (CDN-3688, H11).
pub(crate) async fn record_received_state_move(
    permit: &ApplyPermit<'_>,
    change: &crate::change::Change,
) -> Result<(), DbErr> {
    let Some(state_id) = change.destination_state_id() else {
        return Ok(());
    };
    ticketry_runs::record_board_received_state_move_in(
        permit.transaction(),
        &change.change_id,
        &change.row_id,
        state_id,
        change.row[crate::change::DESTINATION_STATE_GROUP].as_str(),
        &change.mac_id,
    )
    .await
}

/// Apply an already-authored deletion, without rerunning local workflow
/// authorization or producing agent launch effects.
pub(crate) async fn delete(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    change: &crate::change::Change,
) -> Result<(), DbErr> {
    let transaction = permit.transaction();
    let Some(row) = issue::Entity::find_by_id(&change.row_id)
        .one(transaction)
        .await?
    else {
        return Ok(());
    };
    if change.row["project_id"].as_str() != Some(row.project_id.as_str()) {
        return Err(DbErr::Custom(
            "ticket delete cannot cross project scope".into(),
        ));
    }
    let revision = project::Entity::update_many()
        .col_expr(
            project::Column::StateRevision,
            Expr::col(project::Column::StateRevision).add(1),
        )
        .filter(project::Column::Id.eq(&row.project_id))
        .exec_with_returning(transaction)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| DbErr::Custom("ticket delete references a missing project".into()))?
        .state_revision;
    // Imported attachments with no digest stay local, and their legacy
    // foreign key has no cascade. Do not unlink any file or blob.
    ticketry_entities::attachment::Entity::delete_many()
        .filter(ticketry_entities::attachment::Column::IssueId.eq(&row.id))
        .exec(transaction)
        .await?;
    issue::Entity::delete_by_id(&row.id)
        .exec(transaction)
        .await?;
    // The local document registry has no FK. Delete its references without
    // sending paths or touching any design file.
    let uuid = uuid::Uuid::parse_str(&row.id)
        .map_err(|_| DbErr::Custom("ticket delete has an invalid identity".into()))?;
    let spellings = [uuid.simple().to_string(), uuid.hyphenated().to_string()];
    design_document::Entity::delete_many()
        .filter(
            design_document::Column::TaskId
                .is_in(spellings.clone())
                .or(design_document::Column::ModuleId.is_in(spellings)),
        )
        .exec(transaction)
        .await?;
    let occurred_at = sea_orm::prelude::DateTimeUtc::from_timestamp_millis(change.physical_ms)
        .ok_or_else(|| DbErr::Custom("invalid ticket delete time".into()))?;
    let payload = json!({
        "workItemId": row.id, "projectId": row.project_id,
        "changeKind": "deleted", "membershipChanged": true,
        "revision": revision, "occurredAt": occurred_at.to_rfc3339(),
        "parentId": row.parent_id, "moduleId": row.module_id,
        "stateId": row.state_id, "isArchived": row.is_archived,
    });
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    events
        .append(
            transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id: &row.project_id,
                event_kind: "work_item.changed",
                payload_version: 1,
                subject_kind: "work_item",
                subject_id: &row.id,
                agent_run_id: None,
                automation_attempt_id: None,
                work_item_id: Some(&row.id),
                payload: &payload,
            },
        )
        .await
        .map_err(|error| DbErr::Custom(error.to_string()))?;
    Ok(())
}

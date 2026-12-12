//! Publish committed versions of received workflow state and sprint rows.

use sea_orm::{sea_query::Expr, ColumnTrait, DbErr, EntityTrait, ExprTrait, QueryFilter};
use serde_json::{json, Value};
use ticketry_entities::{project, sprint, state};
use ticketry_runs::{NewStatusEvent, StatusEventRepository};

use super::ApplyPermit;

pub(super) async fn workflow_state(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    row_id: &str,
    inserted: bool,
    written: &[&str],
) -> Result<(), DbErr> {
    let row = state::Entity::find_by_id(row_id)
        .one(permit.transaction())
        .await?
        .ok_or_else(|| DbErr::Custom("received workflow state is absent".into()))?;
    append(
        permit,
        events,
        &row.project_id,
        "workflow_state.changed",
        "workflow_state",
        &row.id,
        json!({
            "stateId": row.id,
            "projectId": row.project_id,
            "changeKind": change_kind(inserted, written, "sort_order"),
            "occurredAt": row.updated_at.and_utc().to_rfc3339(),
            "state": {
                "id": row.id,
                "project_id": row.project_id,
                "name": row.name,
                "group": row.group,
                "color": row.color,
                "sort_order": row.sort_order,
            },
        }),
    )
    .await
}

pub(super) async fn sprint(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    row_id: &str,
    inserted: bool,
    written: &[&str],
) -> Result<(), DbErr> {
    let transaction = permit.transaction();
    let row = sprint::Entity::find_by_id(row_id)
        .one(transaction)
        .await?
        .ok_or_else(|| DbErr::Custom("received sprint is absent".into()))?;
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
        .ok_or_else(|| DbErr::Custom("received sprint references a missing project".into()))?
        .state_revision;
    append(
        permit,
        events,
        &row.project_id,
        "sprint.changed",
        "sprint",
        &row.id,
        json!({
            "projectId": row.project_id,
            "sprintId": row.id,
            "changeKind": change_kind(inserted, written, "rank"),
            "revision": revision,
            "rank": row.rank,
            "occurredAt": row.updated_at.and_utc().to_rfc3339(),
        }),
    )
    .await
}

fn change_kind(inserted: bool, written: &[&str], order_field: &str) -> &'static str {
    if inserted {
        "created"
    } else if written.contains(&order_field) {
        "reordered"
    } else {
        "updated"
    }
}

async fn append(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    project_id: &str,
    event_kind: &str,
    subject_kind: &str,
    subject_id: &str,
    payload: Value,
) -> Result<(), DbErr> {
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    events
        .append(
            permit.transaction(),
            NewStatusEvent {
                event_id: &event_id,
                project_id,
                event_kind,
                payload_version: 1,
                subject_kind,
                subject_id,
                agent_run_id: None,
                automation_attempt_id: None,
                work_item_id: None,
                payload: &payload,
            },
        )
        .await
        .map_err(|error| DbErr::Custom(error.to_string()))?;
    Ok(())
}

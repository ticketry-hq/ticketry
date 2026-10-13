//! Atomic replacement preserves the exhausted pipeline if any resume write fails.
use super::records;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::{
    issue, merge_turn, stage_pipeline_run as run, stage_pipeline_step_attempt as attempt,
    status_event,
};

pub(super) async fn replace(
    database: &sea_orm::DatabaseConnection,
    mut previous: run::Model,
    replacement: run::ActiveModel,
    pending: Option<attempt::ActiveModel>,
) -> Result<run::Model, String> {
    let transaction = ticketry_work_management::begin_write(database)
        .await
        .map_err(|e| e.to_string())?;
    let persisted = run::Entity::find_by_id(&previous.id)
        .one(&transaction)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("pipeline run not found")?;
    if persisted.status != "held" {
        return Err("pipeline_not_held".into());
    }
    previous.status = "cancelled".into();
    previous.updated_at = records::now();
    let active: run::ActiveModel = previous.clone().into();
    active
        .reset_all()
        .update(&transaction)
        .await
        .map_err(|e| e.to_string())?;
    merge_turn::Entity::delete_many()
        .filter(merge_turn::Column::IssueId.eq(&previous.issue_id))
        .exec(&transaction)
        .await
        .map_err(|e| e.to_string())?;
    let replacement = replacement
        .insert(&transaction)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(pending) = pending {
        pending
            .insert(&transaction)
            .await
            .map_err(|e| e.to_string())?;
    }
    let task = issue::Entity::find_by_id(&previous.issue_id)
        .one(&transaction)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("pipeline work item is missing")?;
    for row in [&previous, &replacement] {
        status_event::ActiveModel {
            cursor: Default::default(), event_id: Set(records::id()), project_id: Set(task.project_id.clone()),
            event_kind: Set("stage_pipeline_changed".into()), payload_version: Set(1),
            subject_kind: Set("stage_pipeline_run".into()), subject_id: Set(row.id.clone()),
            agent_run_id: Set(row.agent_run_id.clone()), automation_attempt_id: Set(None), work_item_id: Set(Some(row.issue_id.clone())),
            payload: Set(serde_json::json!({"pipelineRunId":row.id,"status":row.status,"currentStepIndex":row.current_step_index,"heldReason":row.held_reason}).to_string()),
            committed_at: Set(records::now()),
        }.insert(&transaction).await.map_err(|e| e.to_string())?;
    }
    transaction.commit().await.map_err(|e| e.to_string())?;
    ticketry_runs::RunsServices::new(database.clone())
        .outbox()
        .events()
        .wake_committed();
    Ok(replacement)
}

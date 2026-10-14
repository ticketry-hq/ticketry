use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder,
};
use ticketry_entities::{
    issue, stage_pipeline_run as run, stage_pipeline_step_attempt as attempt, status_event,
};

pub(crate) fn now() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true)
}
pub(crate) fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub(crate) fn compact(value: &str) -> String {
    value.replace('-', "")
}

pub(crate) async fn current(
    db: &DatabaseConnection,
    run: &run::Model,
) -> Result<Option<attempt::Model>, String> {
    attempt::Entity::find()
        .filter(attempt::Column::PipelineRunId.eq(&run.id))
        .filter(attempt::Column::StepIndex.eq(run.current_step_index))
        .order_by_desc(attempt::Column::AttemptNumber)
        .order_by_desc(attempt::Column::CreatedAt)
        .order_by_desc(attempt::Column::Id)
        .one(db)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) fn pending(
    run: &run::Model,
    step_id: &str,
    kind: &str,
    number: i32,
) -> attempt::ActiveModel {
    attempt::ActiveModel {
        id: Set(id()),
        pipeline_run_id: Set(run.id.clone()),
        step_id: Set(step_id.to_owned()),
        step_index: Set(run.current_step_index),
        attempt_number: Set(number),
        step_kind: Set(kind.to_owned()),
        purpose: Set("execute".into()),
        status: Set("pending".into()),
        agent_run_id: Set(run.agent_run_id.clone()),
        delivery_marker: Set(None),
        exit_code: Set(None),
        full_log_path: Set(None),
        agent_summary: Set(None),
        output: Set(None),
        failure_reason: Set(None),
        created_at: Set(now()),
        updated_at: Set(now()),
        merge_phase: Set(None),
        requested_at: Set(None),
        base_tip: Set(None),
        integrated_range: Set(None),
    }
}

/// Give an interrupted turn a new effect identity while retaining queue and budget.
pub(crate) async fn replace_interrupted(
    db: &DatabaseConnection,
    run: &run::Model,
    original: &attempt::Model,
) -> Result<attempt::Model, String> {
    let mut replacement = pending(
        run,
        &original.step_id,
        &original.step_kind,
        original.attempt_number,
    );
    replacement.requested_at = Set(original.requested_at.clone());
    replacement.merge_phase =
        Set((original.step_kind == "merge").then(|| "waiting_for_turn".into()));
    // Equal attempt budgets are ordered by immutable creation time, never by
    // the older interrupted row's later status-event timestamp.
    if let Ok(previous) = chrono::DateTime::parse_from_rfc3339(&original.created_at) {
        let created =
            Utc::now().max(previous.with_timezone(&Utc) + chrono::Duration::nanoseconds(1));
        replacement.created_at = Set(created.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true));
    }
    replacement
        .insert(db)
        .await
        .map_err(|error| error.to_string())
}

/// Persist each observable phase and its status-feed event in the same transaction.
pub(crate) async fn save(
    db: &DatabaseConnection,
    mut row: attempt::Model,
    run: &run::Model,
) -> Result<attempt::Model, String> {
    row.updated_at = now();
    let tx = ticketry_work_management::begin_write(db)
        .await
        .map_err(|e| e.to_string())?;
    let persisted = run::Entity::find_by_id(&run.id)
        .one(&tx)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("pipeline run is missing")?;
    if persisted.status == "cancelled" {
        return attempt::Entity::find_by_id(&row.id)
            .one(&tx)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("step attempt is missing".into());
    }
    let model: attempt::ActiveModel = row.into();
    let row = model
        .reset_all()
        .update(&tx)
        .await
        .map_err(|e| e.to_string())?;
    let task = issue::Entity::find_by_id(&run.issue_id)
        .one(&tx)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("pipeline work item is missing")?;
    status_event::ActiveModel {
        cursor: Default::default(), event_id: Set(id()), project_id: Set(task.project_id),
        event_kind: Set("stage_pipeline_changed".into()), payload_version: Set(1),
        subject_kind: Set("stage_pipeline_step_attempt".into()), subject_id: Set(row.id.clone()),
        agent_run_id: Set(row.agent_run_id.clone()), automation_attempt_id: Set(None), work_item_id: Set(Some(run.issue_id.clone())),
        payload: Set(serde_json::json!({"pipelineRunId":run.id,"attemptId":row.id,"status":row.status,"mergePhase":row.merge_phase,"baseTip":row.base_tip,"integratedRange":row.integrated_range,"failureReason":row.failure_reason}).to_string()), committed_at: Set(now()),
    }.insert(&tx).await.map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    ticketry_runs::RunsServices::new(db.clone())
        .outbox()
        .events()
        .wake_committed();
    Ok(row)
}

pub(crate) async fn save_run(
    db: &DatabaseConnection,
    mut row: run::Model,
) -> Result<run::Model, String> {
    row.updated_at = now();
    let tx = ticketry_work_management::begin_write(db)
        .await
        .map_err(|e| e.to_string())?;
    let persisted = run::Entity::find_by_id(&row.id)
        .one(&tx)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("pipeline run is missing")?;
    if persisted.status == "cancelled" {
        return Ok(persisted);
    }
    let active: run::ActiveModel = row.into();
    let row = active
        .reset_all()
        .update(&tx)
        .await
        .map_err(|e| e.to_string())?;
    let task = issue::Entity::find_by_id(&row.issue_id)
        .one(&tx)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("pipeline work item is missing")?;
    status_event::ActiveModel {
        cursor: Default::default(), event_id: Set(id()), project_id: Set(task.project_id),
        event_kind: Set("stage_pipeline_changed".into()), payload_version: Set(1),
        subject_kind: Set("stage_pipeline_run".into()), subject_id: Set(row.id.clone()),
        agent_run_id: Set(row.agent_run_id.clone()), automation_attempt_id: Set(None), work_item_id: Set(Some(row.issue_id.clone())),
        payload: Set(serde_json::json!({"pipelineRunId":row.id,"status":row.status,"currentStepIndex":row.current_step_index,"heldReason":row.held_reason}).to_string()), committed_at: Set(now()),
    }.insert(&tx).await.map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    ticketry_runs::RunsServices::new(db.clone())
        .outbox()
        .events()
        .wake_committed();
    Ok(row)
}

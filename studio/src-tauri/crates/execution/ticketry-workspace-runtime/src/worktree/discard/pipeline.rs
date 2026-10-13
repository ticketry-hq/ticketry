//! Owner-caused discard cancels execution ownership without consuming a budget.
use super::{error::WorktreeDiscardError, plan::DiscardPlan};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseTransaction,
    DbBackend, EntityTrait, QueryFilter, Statement,
};
use ticketry_entities::{
    issue, stage_pipeline_run as run, stage_pipeline_step_attempt as attempt, status_event,
};

pub(super) async fn cancel(
    transaction: &DatabaseTransaction,
    plan: &DiscardPlan,
) -> Result<(), WorktreeDiscardError> {
    if transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='stage_pipeline_runs'"
                .to_owned(),
        ))
        .await?
        .is_none()
    {
        return Ok(());
    }
    let rows = run::Entity::find()
        .filter(run::Column::WorktreeId.eq(&plan.worktree_id))
        .filter(run::Column::Status.is_in(["running", "held"]))
        .all(transaction)
        .await?;
    let now = chrono::Utc::now().to_rfc3339();
    for row in rows {
        run::Entity::update_many()
            .col_expr(
                run::Column::Status,
                sea_orm::sea_query::Expr::value("cancelled"),
            )
            .col_expr(
                run::Column::UpdatedAt,
                sea_orm::sea_query::Expr::value(now.clone()),
            )
            .filter(run::Column::Id.eq(&row.id))
            .exec(transaction)
            .await?;
        attempt::Entity::update_many()
            .col_expr(
                attempt::Column::Status,
                sea_orm::sea_query::Expr::value("cancelled"),
            )
            .col_expr(
                attempt::Column::UpdatedAt,
                sea_orm::sea_query::Expr::value(now.clone()),
            )
            .filter(attempt::Column::PipelineRunId.eq(&row.id))
            .filter(attempt::Column::Status.is_in(["pending", "running", "interrupted"]))
            .exec(transaction)
            .await?;
        if let Some(task) = issue::Entity::find_by_id(&row.issue_id)
            .one(transaction)
            .await?
        {
            status_event::ActiveModel {
                cursor: Default::default(), event_id: Set(uuid::Uuid::new_v4().simple().to_string()), project_id: Set(task.project_id),
                event_kind: Set("stage_pipeline_changed".into()), payload_version: Set(1),
                subject_kind: Set("stage_pipeline_run".into()), subject_id: Set(row.id.clone()),
                agent_run_id: Set(row.agent_run_id), automation_attempt_id: Set(None), work_item_id: Set(Some(row.issue_id)),
                payload: Set(serde_json::json!({"pipelineRunId":row.id,"status":"cancelled","reason":"worktree_discarded"}).to_string()),
                committed_at: Set(now.clone()),
            }.insert(transaction).await?;
        }
    }
    Ok(())
}

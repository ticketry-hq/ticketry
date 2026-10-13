//! Agent transitions cannot bypass a durable pipeline's check gate.
use super::super::CommandError;
use sea_orm::{ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, Statement};
use ticketry_entities::stage_pipeline_run;

pub(super) async fn admit(
    database: &impl ConnectionTrait,
    issue_id: &str,
) -> Result<(), CommandError> {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return Ok(());
    }
    if database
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
    let active = stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::IssueId.eq(issue_id))
        .filter(stage_pipeline_run::Column::Status.is_in(["running", "held"]))
        .one(database)
        .await?;
    if let Some(run) = active {
        return Err(CommandError::Rejected {
            code: if run.status == "held" { "pipeline_held" } else { "pipeline_in_progress" },
            field: Some("state"),
            message: "This stage pipeline gates state changes. Complete the current agent step with complete_pipeline_step; a Held pipeline requires Retry step.".to_owned(),
        });
    }
    Ok(())
}

/// A human override cancels stage ownership in the same transition transaction.
/// Pipeline-origin success deliberately never enters this cancellation path.
pub(super) async fn cancel_for_human_move(
    database: &impl ConnectionTrait,
    issue_id: &str,
    project_id: &str,
) -> Result<(), CommandError> {
    use sea_orm::{ActiveModelTrait, Set};
    use ticketry_entities::{merge_turn, stage_pipeline_step_attempt as attempt, status_event};
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines)
        || !table_exists(database, "stage_pipeline_runs").await?
    {
        return Ok(());
    }
    let runs = stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::IssueId.eq(issue_id))
        .filter(stage_pipeline_run::Column::Status.is_in(["running", "held"]))
        .all(database)
        .await?;
    for run in runs {
        let now = chrono::Utc::now().to_rfc3339();
        stage_pipeline_run::Entity::update_many()
            .col_expr(
                stage_pipeline_run::Column::Status,
                sea_orm::sea_query::Expr::value("cancelled"),
            )
            .col_expr(
                stage_pipeline_run::Column::UpdatedAt,
                sea_orm::sea_query::Expr::value(now.clone()),
            )
            .filter(stage_pipeline_run::Column::Id.eq(&run.id))
            .exec(database)
            .await?;
        if table_exists(database, "merge_turns").await? {
            merge_turn::Entity::delete_many()
                .filter(merge_turn::Column::IssueId.eq(issue_id))
                .exec(database)
                .await?;
        }
        if table_exists(database, "stage_pipeline_step_attempts").await? {
            attempt::Entity::update_many()
                .col_expr(
                    attempt::Column::Status,
                    sea_orm::sea_query::Expr::value("cancelled"),
                )
                .col_expr(
                    attempt::Column::UpdatedAt,
                    sea_orm::sea_query::Expr::value(now.clone()),
                )
                .filter(attempt::Column::PipelineRunId.eq(&run.id))
                .filter(attempt::Column::Status.is_in(["pending", "running", "interrupted"]))
                .exec(database)
                .await?;
        }
        if table_exists(database, "runs_status_events").await? {
            status_event::ActiveModel {
                cursor: Default::default(),
                event_id: Set(uuid::Uuid::new_v4().to_string()),
                project_id: Set(project_id.to_owned()),
                event_kind: Set("stage_pipeline_changed".to_owned()),
                payload_version: Set(1),
                subject_kind: Set("stage_pipeline_run".to_owned()),
                subject_id: Set(run.id.clone()),
                agent_run_id: Set(run.agent_run_id),
                automation_attempt_id: Set(None),
                work_item_id: Set(Some(issue_id.to_owned())),
                payload: Set(
                    serde_json::json!({"pipelineRunId":run.id,"status":"cancelled"}).to_string(),
                ),
                committed_at: Set(now),
            }
            .insert(database)
            .await?;
        }
    }
    Ok(())
}

async fn table_exists(
    database: &impl ConnectionTrait,
    table: &str,
) -> Result<bool, sea_orm::DbErr> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",
            [table.into()],
        ))
        .await?
        .is_some())
}

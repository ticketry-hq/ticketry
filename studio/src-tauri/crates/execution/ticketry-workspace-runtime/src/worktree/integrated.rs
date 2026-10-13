//! Durable evidence of a completed run-worktree Merge step.
use sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter, QueryOrder};
use ticketry_entities::{stage_pipeline_run, stage_pipeline_step_attempt};

pub(crate) async fn tip(
    database: &DatabaseConnection,
    worktree_id: &str,
) -> Result<Option<String>, DbErr> {
    let runs = stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::WorktreeId.eq(worktree_id))
        .all(database)
        .await?;
    if runs.is_empty() {
        return Ok(None);
    }
    let attempt = stage_pipeline_step_attempt::Entity::find()
        .filter(
            stage_pipeline_step_attempt::Column::PipelineRunId
                .is_in(runs.into_iter().map(|run| run.id)),
        )
        .filter(stage_pipeline_step_attempt::Column::StepKind.eq("merge"))
        .filter(stage_pipeline_step_attempt::Column::Status.eq("passed"))
        .filter(stage_pipeline_step_attempt::Column::MergePhase.eq("integrated"))
        .order_by_desc(stage_pipeline_step_attempt::Column::UpdatedAt)
        .order_by_desc(stage_pipeline_step_attempt::Column::Id)
        .one(database)
        .await?;
    Ok(attempt
        .and_then(|attempt| attempt.integrated_range)
        .and_then(|range| {
            let (base, tip) = range.split_once("..")?;
            let hash = |value: &str| {
                (value.len() == 40 || value.len() == 64)
                    && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            };
            (hash(base) && hash(tip) && base.len() == tip.len()).then(|| tip.to_owned())
        }))
}

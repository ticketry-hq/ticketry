//! Bind the immutable campaign policy to one child's pipeline after placement.
use super::service::compact;
use super::{GraphRunServiceError, GraphRunServiceErrorCode};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::issue;
use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::LaunchPolicyDecision;

/// Refuse replacement before terminal preparation commits a new claim/run.
/// Replaying the same immutable decision can adopt its existing pipeline.
pub(super) async fn ensure_admission(
    database: &DatabaseConnection,
    decision: &LaunchPolicyDecision,
) -> Result<(), GraphRunServiceError> {
    use ticketry_entities::stage_pipeline_run as pipeline;
    if pipeline::Entity::find()
        .filter(pipeline::Column::IssueId.eq(compact(&decision.task_id)))
        .filter(pipeline::Column::Status.is_in(["running", "held"]))
        .filter(pipeline::Column::DecisionId.ne(&decision.decision_id))
        .one(database)
        .await?
        .is_some()
    {
        return Err(GraphRunServiceError::new(
            GraphRunServiceErrorCode::Storage,
            "pipeline_already_active",
            "The child already owns an active immutable stage pipeline.",
        ));
    }
    Ok(())
}

pub(super) async fn adopt_pipeline(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    decision: &LaunchPolicyDecision,
    agent_run_id: &str,
) -> Result<Option<String>, GraphRunServiceError> {
    if decision.pipeline.is_none() {
        return Ok(None);
    }
    let paths = ticketry_launch::LaunchPathsService::new(database.clone())
        .resolve(ticketry_launch::LaunchPathsRequest {
            version: 1,
            scope: ticketry_launch::LaunchScope::Task,
            agent_run_id: agent_run_id.to_owned(),
            project_id: decision.project_id.clone(),
            module_id: Some(decision.module_link.module_id.clone()),
            task_id: Some(decision.task_id.clone()),
            document_id: None,
        })
        .await
        .map_err(|error| {
            GraphRunServiceError::new(
                GraphRunServiceErrorCode::Storage,
                "checkout_unavailable",
                error.to_string(),
            )
        })?;
    let run = crate::StagePipelineService::production(
        database.clone(),
        terminal_launch.clone(),
        ticketry_terminal::TerminalCleanupService::with_tmux(database.clone()),
    )
    .adopt_launch(
        decision,
        paths.working_directory.ok_or_else(|| {
            GraphRunServiceError::new(
                GraphRunServiceErrorCode::Storage,
                "checkout_unavailable",
                "Pipeline checkout is unavailable.",
            )
        })?,
        agent_run_id.to_owned(),
    )
    .await
    .map_err(|error| {
        GraphRunServiceError::new(
            GraphRunServiceErrorCode::Storage,
            "pipeline_start_failed",
            error,
        )
    })?;
    Ok(Some(run.id))
}

pub(super) async fn start_shell_first(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    decision: &LaunchPolicyDecision,
    run_id: Option<String>,
) -> Result<(), GraphRunServiceError> {
    if shell_first(decision) {
        if let Some(run_id) = run_id {
            crate::StagePipelineService::production(
                database.clone(),
                terminal_launch.clone(),
                ticketry_terminal::TerminalCleanupService::with_tmux(database.clone()),
            )
            .advance(&run_id)
            .await
            .map_err(|error| {
                GraphRunServiceError::new(
                    GraphRunServiceErrorCode::Storage,
                    "pipeline_start_failed",
                    error,
                )
            })?;
        }
    }
    Ok(())
}

pub(super) async fn pin_child_state(
    database: &DatabaseConnection,
    decision: &mut LaunchPolicyDecision,
) -> Result<(), GraphRunServiceError> {
    let child = issue::Entity::find_by_id(compact(&decision.task_id))
        .one(database)
        .await?
        .ok_or_else(|| {
            GraphRunServiceError::new(
                GraphRunServiceErrorCode::GraphFacts,
                "task_not_found",
                "Child was not found.",
            )
        })?;
    decision.issue_type_id = child.issue_type_id.clone();
    decision.state_id = child.state_id.ok_or_else(|| {
        GraphRunServiceError::new(
            GraphRunServiceErrorCode::GraphFacts,
            "state_required",
            "Child has no state.",
        )
    })?;
    if let Some(kind) = ticketry_entities::issue_type::Entity::find_by_id(child.issue_type_id)
        .one(database)
        .await?
    {
        decision.policy_version = kind.workflow_revision;
    }
    Ok(())
}

pub(super) fn shell_first(decision: &LaunchPolicyDecision) -> bool {
    decision
        .pipeline
        .as_ref()
        .and_then(|p| p.steps.first())
        .is_some_and(|s| s.kind == ticketry_work_management::StagePipelineStepKind::Shell)
}

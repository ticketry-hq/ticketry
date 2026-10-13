//! A run-only completion signal; the pipeline owns advancement and success moves.
use super::{dispatch::DispatchOutput, RunPrincipal};
use sea_orm::DatabaseConnection;
use serde_json::{json, Map, Value};
use ticketry_agent_execution::StagePipelineService;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::CommandError;

pub(super) async fn complete(
    database: &DatabaseConnection,
    launch: Option<&TerminalLaunchService>,
    cleanup: &TerminalCleanupService,
    principal: &RunPrincipal,
    arguments: &Map<String, Value>,
) -> Result<DispatchOutput, CommandError> {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return Ok(DispatchOutput::direct(
            json!({"ok": false, "code": "edition_capability_unavailable", "capability": "stage_pipelines"}),
        ));
    }
    if principal.is_global() || principal.agent_run_id.is_empty() {
        return Ok(DispatchOutput::direct(
            json!({"ok":false, "code":"run_scope_required", "detail":"Pipeline completion requires an authenticated current run."}),
        ));
    }
    if arguments
        .keys()
        .any(|key| !matches!(key.as_str(), "success" | "summary"))
    {
        return Err(CommandError::validation(
            "Only success and summary are accepted; the authenticated run supplies the identity.",
        ));
    }
    let success = arguments
        .get("success")
        .and_then(Value::as_bool)
        .ok_or_else(|| CommandError::validation("success must be a boolean."))?;
    let summary = match arguments.get("summary") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) if value.len() <= 65536 => Some(value.clone()),
        _ => {
            return Err(CommandError::validation(
                "summary must be a string of at most 65536 bytes or null.",
            ))
        }
    };
    let Some(launch) = launch else {
        return Ok(DispatchOutput::direct(
            json!({"ok":false,"code":"pipeline_completion_unavailable","detail":"The pipeline runtime is unavailable."}),
        ));
    };
    match StagePipelineService::production(database.clone(), launch.clone(), cleanup.clone())
        .complete(&principal.agent_run_id, success, summary)
        .await
    {
        Ok(run) => Ok(DispatchOutput::direct(
            json!({"ok":true, "pipeline_run_id":run.id, "status":run.status, "current_step_index":run.current_step_index, "held_reason":run.held_reason}),
        )),
        Err(error) => Ok(DispatchOutput::direct(
            json!({"ok":false,"code":"pipeline_completion_refused","detail":error}),
        )),
    }
}

/// Retry a held step with a fresh budget, retaining its recorded run worktree.
pub(super) async fn retry(
    database: &DatabaseConnection,
    launch: Option<&TerminalLaunchService>,
    cleanup: &TerminalCleanupService,
    principal: &RunPrincipal,
    arguments: &Map<String, Value>,
) -> Result<DispatchOutput, CommandError> {
    if arguments.keys().any(|key| key != "pipeline_run_id") {
        return Err(CommandError::validation(
            "Only pipeline_run_id is accepted.",
        ));
    }
    let id = arguments
        .get("pipeline_run_id")
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| CommandError::validation("pipeline_run_id is required."))?;
    let Some(launch) = launch else {
        return Ok(DispatchOutput::direct(
            json!({"ok":false,"code":"pipeline_retry_unavailable","detail":"The pipeline runtime is unavailable."}),
        ));
    };
    let service =
        StagePipelineService::production(database.clone(), launch.clone(), cleanup.clone());
    let previous = service
        .get(id)
        .await
        .map_err(|error| CommandError::NotFound(error))?;
    super::scope::task(database, principal, &previous.issue_id).await?;
    match service.retry(id).await {
        Ok(run) => Ok(DispatchOutput::direct(
            json!({"ok":true,"pipeline_run_id":run.id,"status":run.status,"current_step_index":run.current_step_index}),
        )),
        Err(error) => Ok(DispatchOutput::direct(
            json!({"ok":false,"code":"pipeline_retry_refused","detail":error}),
        )),
    }
}

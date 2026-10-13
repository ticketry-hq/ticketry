//! Authenticated completion and scoped retry; the pipeline owns advancement.
use super::{
    scope,
    tool_surface::{ToolCall, TypedTool, TypedTools},
};
use rmcp::schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use ticketry_agent_execution::StagePipelineService;
use ticketry_work_management::CommandError;

pub(super) fn typed_tools() -> TypedTools {
    use ticketry_edition::EditionCapability::StagePipelines;
    TypedTools::default()
        .with(TypedTool::new("complete_pipeline_step", "Complete the current authenticated run's active Agent or Merge step. Ticketry runs checks, integrates run worktrees and applies the configured success move; no run identity can be supplied.", complete).requires(StagePipelines).run_only())
        .with(TypedTool::new("retry_stage_pipeline_step", "Retry a held pipeline's current step with a fresh budget in its retained run worktree. The caller must have access to the pipeline's project.", retry).requires(StagePipelines))
}

#[derive(Deserialize, JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
struct Completion {
    success: bool,
    #[serde(default)]
    #[schemars(length(max = 65536))]
    summary: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
struct Retry {
    #[schemars(length(min = 1))]
    pipeline_run_id: String,
}

async fn complete(call: ToolCall, completion: Completion) -> Result<Value, CommandError> {
    let principal = &call.principal;
    if principal.is_global() || principal.agent_run_id.is_empty() {
        return Ok(
            json!({"ok":false, "code":"run_scope_required", "detail":"Pipeline completion requires an authenticated current run."}),
        );
    }
    if completion
        .summary
        .as_ref()
        .is_some_and(|summary| summary.len() > 65536)
    {
        return Err(CommandError::validation(
            "summary must be a string of at most 65536 bytes or null.",
        ));
    }
    let Some(launch) = call.terminal_launch else {
        return Ok(
            json!({"ok":false,"code":"pipeline_completion_unavailable","detail":"The pipeline runtime is unavailable."}),
        );
    };
    match StagePipelineService::production(call.database, launch, call.terminal_cleanup)
        .complete(
            &principal.agent_run_id,
            completion.success,
            completion.summary,
        )
        .await
    {
        Ok(run) => Ok(
            json!({"ok":true, "pipeline_run_id":run.id, "status":run.status, "current_step_index":run.current_step_index, "held_reason":run.held_reason}),
        ),
        Err(error) => Ok(json!({"ok":false,"code":"pipeline_completion_refused","detail":error})),
    }
}

async fn retry(call: ToolCall, retry: Retry) -> Result<Value, CommandError> {
    let id = &retry.pipeline_run_id;
    if id.trim().is_empty() {
        return Err(CommandError::validation("pipeline_run_id is required."));
    }
    let Some(launch) = call.terminal_launch else {
        return Ok(
            json!({"ok":false,"code":"pipeline_retry_unavailable","detail":"The pipeline runtime is unavailable."}),
        );
    };
    let service =
        StagePipelineService::production(call.database.clone(), launch, call.terminal_cleanup);
    let previous = service.get(id).await.map_err(CommandError::NotFound)?;
    scope::task(&call.database, &call.principal, &previous.issue_id).await?;
    match service.retry(id).await {
        Ok(run) => Ok(
            json!({"ok":true,"pipeline_run_id":run.id,"status":run.status,"current_step_index":run.current_step_index}),
        ),
        Err(error) => Ok(json!({"ok":false,"code":"pipeline_retry_refused","detail":error})),
    }
}

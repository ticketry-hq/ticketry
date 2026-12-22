//! The prompt one launch decision composes, with the launch paths it was
//! composed against. A fresh launch, a handoff and a Run press into a running
//! chat all send this same text, so "was this prompt already sent" compares
//! like with like (CDN-3634).

use sea_orm::DatabaseConnection;

use ticketry_launch::{
    compose_task_prompt, LaunchPathsRequest, LaunchPathsService, LaunchPathsView, LaunchScope,
    TaskPromptSource,
};
use ticketry_work_management::{CallerScope, LaunchPolicyDecision};

/// Resolves `decision`'s task paths and composes its prompt (stage skills
/// and design directory included).
pub(crate) async fn compose(
    database: &DatabaseConnection,
    decision: &LaunchPolicyDecision,
) -> Result<(LaunchPathsView, String), String> {
    let paths = LaunchPathsService::new(database.clone())
        .resolve(LaunchPathsRequest {
            version: 1,
            scope: LaunchScope::Task,
            agent_run_id: launch_attempt_id(decision).to_owned(),
            project_id: decision.project_id.clone(),
            module_id: Some(decision.module_link.module_id.clone()),
            task_id: Some(decision.task_id.clone()),
            document_id: None,
        })
        .await
        .map_err(|error| error.code_str().to_owned())?;
    let prompt = compose_task_prompt(
        database,
        TaskPromptSource {
            task_id: &decision.task_id,
            module_id: &decision.module_link.module_id,
            local_module_folder: decision.module_link.path.as_deref().unwrap_or_default(),
            state_name: decision.state_name.as_deref(),
            workflow_prompt: &decision.prompt,
            stage_skills: &decision.stage_skills,
            additional_user_input: None,
            design_directory: paths.design_directory_relative.as_deref(),
            design_directory_root: paths.design_directory.as_deref(),
        },
    )
    .await
    .map_err(|error| error.to_string())?;
    Ok((paths, prompt))
}

/// The identity a launch of `decision` runs under: Run Now's is its
/// decision, every other caller's its idempotency key.
pub(crate) fn launch_attempt_id(decision: &LaunchPolicyDecision) -> &str {
    match decision.caller_scope {
        CallerScope::RunNow => &decision.decision_id,
        _ => &decision.idempotency_key,
    }
}

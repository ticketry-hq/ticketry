//! Start the destination’s fresh chat through ordinary ticket launch authority.

use ticketry_launch::{
    chat_ticket_checkout, compose_task_prompt, CreateTerminalSession, LaunchPathsRequest,
    LaunchPathsService, LaunchScope, TaskPromptSource, TerminalLaunchKind,
};
use ticketry_runs::{BoardChatMove, FreshBoardChatMove, RunHostKind};
use ticketry_work_management::{CallerScope, LaunchPolicyRequest, LaunchPolicyResolver};
use ticketry_workspace_runtime::{MoveCodeTransfer, WorktreeOperations};

use super::{display, BoardCommandRuntime, ConfirmedBy, FinishMove};
use crate::desktop::board_commands::move_links::links;

pub(super) async fn start(
    runtime: BoardCommandRuntime<'_>,
    worktrees: &WorktreeOperations,
    code: &MoveCodeTransfer,
    movement: &BoardChatMove,
    request: &FinishMove,
) -> Result<(), String> {
    let permit = &request.permit;
    let unavailable = "This Mac could not verify the destination chat and checkout.";
    let path = worktrees
        .verified_move_checkout(code)
        .await
        .map_err(display)?;
    let launch_key = request.launch_key().map_err(display)?;
    let decision = LaunchPolicyResolver::new(runtime.database.clone())
        .resolve_for_person(
            LaunchPolicyRequest {
                chat_environment_id: Some(runtime.environment.to_owned()),
                task_id: movement.issue_id.clone(),
                destination_state_id: None,
                provider_override: None,
                caller_scope: CallerScope::Interactive,
                idempotency_key: launch_key.clone(),
                handoff: false,
                host: Some(RunHostKind::T3_THREAD.into()),
                // The code is already on this Mac, whatever the ticket saved.
                pick: ticketry_work_management::LaunchPick {
                    here: true,
                    ..Default::default()
                },
            },
            &permit.scope.requester_person_id,
        )
        .await
        .map_err(|error| match error.code() {
            "ticket_closed" => error.to_string(),
            _ => unavailable.to_owned(),
        })?;
    if decision.profile.is_some()
        || !links(runtime.host)
            .provider_signed_in(&decision.provider)
            .await
    {
        return Err("The destination’s ticket-chat provider needs a local sign-in.".into());
    }
    let provenance = FreshBoardChatMove {
        movement,
        checkout: &path,
        requester_person_id: &permit.scope.requester_person_id,
        requires_remote_launch_consent: permit.confirmed_by == ConfirmedBy::Source,
    };
    provenance
        .verify_source(runtime.database)
        .await
        .map_err(|_| unavailable)?;
    let link = links(runtime.host)
        .original_chat_url(&permit.source_environment, &movement.source.thread_id)
        .await
        .map_err(|_| "The destination could not resolve a link to the original chat.")?;
    if link.len() > 2048 || link.chars().any(char::is_control) {
        return Err(unavailable.into());
    }
    let checkout = chat_ticket_checkout(
        runtime.database,
        &decision.project_id,
        &decision.module_link.module_id,
        &decision.task_id,
    )
    .await
    .map_err(|_| unavailable)?;
    // The verified Move checkout is canonical; the ticket checkout keeps the
    // Module folder's own spelling, which may pass through a symbolic link.
    if std::fs::canonicalize(&checkout.folder).ok().as_deref() != Some(path.as_path())
        || checkout.branch != code.branch
    {
        return Err(unavailable.into());
    }
    // The launch records the ticket checkout's spelling as its folder.
    let provenance = FreshBoardChatMove {
        checkout: std::path::Path::new(&checkout.folder),
        ..provenance
    };
    let paths = LaunchPathsService::new(runtime.database.clone())
        .resolve(LaunchPathsRequest {
            version: 1,
            scope: LaunchScope::Task,
            agent_run_id: movement.destination.run_id.clone(),
            project_id: decision.project_id.clone(),
            module_id: Some(decision.module_link.module_id.clone()),
            task_id: Some(decision.task_id.clone()),
            document_id: None,
        })
        .await
        .map_err(|_| unavailable)?;
    let context = compose_task_prompt(
        runtime.database,
        TaskPromptSource {
            task_id: &decision.task_id,
            module_id: &decision.module_link.module_id,
            local_module_folder: decision.module_link.path.as_deref().unwrap_or_default(),
            state_name: decision.state_name.as_deref(),
            workflow_prompt: "",
            stage_skills: &decision.stage_skills,
            additional_user_input: None,
            design_directory: paths.design_directory_relative.as_deref(),
            design_directory_root: paths.design_directory.as_deref(),
        },
    )
    .await
    .map_err(|_| unavailable)?;
    let launch = CreateTerminalSession {
        chat_environment_id: Some(runtime.environment.to_owned()),
        client_request_id: launch_key,
        project_id: decision.project_id.clone(),
        issue_id: decision.task_id.clone(),
        module_id: decision.module_link.module_id.clone(),
        target_id: decision.task_id.clone(),
        kind: TerminalLaunchKind::Task,
        provider: Some(decision.provider.clone()),
        profile: decision.profile.clone(),
        model: decision.model.clone(),
        reasoning: decision.reasoning.clone(),
        policy_reference: Some(decision.policy_identity.clone()),
        prompt: Some(format!(
            "This is a fresh Ticketry chat for the same ticket after moving its checkout. \
             The original chat remains readable here: <{link}>\n\n{context}",
        )),
        resume_from_agent_run_id: None,
        automation_attempt_id: None,
        required_skills: decision.required_skills.clone(),
        stage_skills: decision.stage_skills.clone(),
        working_directory_identity: format!("task:{}", decision.task_id.replace('-', "")),
        design_directory_identity: None,
        document_relative_path: None,
        host: Some(RunHostKind::T3Thread),
        columns: 120,
        rows: 32,
    };
    if worktrees
        .verified_move_checkout(code)
        .await
        .map_err(display)?
        != path
    {
        return Err(unavailable.into());
    }
    if provenance.requires_remote_launch_consent {
        ticketry_settings::require_remote_launch_consent(runtime.database)
            .await
            .map_err(|_| "This Mac no longer accepts launches from other Macs.")?;
    }
    let prepared = runtime
        .terminal_launch
        .prepare_chat_ticket_in_checkout(launch, &decision, &provenance, &checkout)
        .await
        .map_err(|error| match error.code_str() {
            "chat_host_unavailable" => "This Mac’s ticket chat host is unavailable.",
            "chat_provider_unsupported" => "This Mac’s chat host cannot use the selected provider.",
            "chat_profile_unsupported" => "This Mac’s chat host cannot use the selected profile.",
            "chat_folder_not_a_checkout" | "module_folder_unusable" => {
                "This Mac could not verify the ticket checkout for the fresh chat."
            }
            _ => "This Mac could not prepare the fresh ticket chat.",
        })?;
    runtime
        .terminal_launch
        .start_chat_ticket(prepared)
        .await
        .map_err(|_| unavailable)?;
    Ok(())
}

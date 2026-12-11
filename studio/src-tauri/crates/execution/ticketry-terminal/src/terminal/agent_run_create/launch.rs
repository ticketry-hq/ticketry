//! The chat launch sequence: prepare with the chat participant, claim, start.
//!
//! Preparation goes through the Terminal Launch boundary, so the launch
//! material and the chat host's own rows commit in one IMMEDIATE transaction
//! and `terminal_launch_material` keeps its only writer. The send is the
//! slot's `dyn RunHost`; nothing here speaks T3. The order mirrors a terminal
//! launch: the lease is claimed before the host is touched.

use sea_orm::{DatabaseConnection, EntityTrait};
use seaography::async_graphql::{Error, Result};
use ticketry_entities::agent_run;
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, CreateTerminalSession, RunHostError, TerminalLaunchError,
    TerminalLaunchKind,
};
use ticketry_runs::RunHostKind;

use super::typed;
use crate::terminal::launch::TerminalLaunchService;

pub(super) struct ChatLaunchInput {
    pub(super) chat_environment_id: Option<String>,
    pub(super) client_request_id: String,
    pub(super) project_id: String,
    pub(super) module_id: String,
    pub(super) provider: Option<String>,
    pub(super) model: Option<String>,
    pub(super) prompt: String,
}

fn compact(value: &str) -> String {
    value.trim().replace('-', "").to_ascii_lowercase()
}

fn request(input: ChatLaunchInput) -> CreateTerminalSession {
    CreateTerminalSession {
        chat_environment_id: input.chat_environment_id,
        client_request_id: input.client_request_id,
        project_id: input.project_id,
        issue_id: input.module_id.clone(),
        target_id: input.module_id.clone(),
        working_directory_identity: format!("module:{}", compact(&input.module_id)),
        module_id: input.module_id,
        kind: TerminalLaunchKind::Instant,
        provider: input.provider,
        profile: None,
        model: input.model,
        reasoning: None,
        policy_reference: None,
        prompt: Some(input.prompt),
        resume_from_agent_run_id: None,
        automation_attempt_id: None,
        required_skills: Vec::new(),
        stage_skills: Vec::new(),
        design_directory_identity: None,
        document_relative_path: None,
        host: Some(RunHostKind::T3Thread),
        // A chat has no terminal; the geometry only satisfies validation.
        columns: 80,
        rows: 24,
    }
}

pub(super) async fn launch_chat(
    service: &TerminalLaunchService,
    database: &DatabaseConnection,
    slot: &ChatHostSlot,
    input: ChatLaunchInput,
) -> Result<agent_run::Model> {
    let host = slot.ready_for_environment(input.chat_environment_id.as_deref(), false).map_err(host_error)?;
    let participant = host.preparation_participant().map_err(host_error)?;
    let project_id = input.project_id.clone();
    let prepared = service
        .prepare_chat(request(input), participant)
        .await
        .map_err(launch_error)?;
    if prepared.reused {
        return reload(database, &prepared.agent_run_id).await;
    }
    // A lease someone else holds means another caller is already sending;
    // recovery settles whatever it leaves.
    let Ok(lease_owner) = service.claim_chat(&prepared.effect_id).await else {
        return reload(database, &prepared.agent_run_id).await;
    };
    let run = reload(database, &prepared.agent_run_id).await?;
    let started = host
        .start(ChatStartRequest {
            agent_run_id: run.id.clone(),
            effect_id: prepared.effect_id,
            lease_owner,
            project_id,
            worktree_path: run.cwd.clone().unwrap_or_default(),
            provider: run.agent.clone().unwrap_or_default(),
            model: run.launch_model.clone(),
            prompt: run.initial_prompt.clone().unwrap_or_default(),
            ticket: None,
        })
        .await;
    // Once the lease is held the launch is journaled and recovery will send
    // or settle it, so only a refusal is an error; any other outcome is a
    // launching run.
    match started {
        Err(error @ RunHostError::Rejected { .. }) => Err(host_error(error)),
        Ok(()) | Err(_) => reload(database, &run.id).await,
    }
}

async fn reload(database: &DatabaseConnection, agent_run_id: &str) -> Result<agent_run::Model> {
    agent_run::Entity::find_by_id(agent_run_id)
        .one(database)
        .await
        .map_err(|_| typed("chat_launch_failed", "The chat run could not be read."))?
        .ok_or_else(|| typed("chat_launch_failed", "The chat run could not be read."))
}

fn launch_error(error: TerminalLaunchError) -> Error {
    typed(error.code_str(), &error.to_string())
}

fn host_error(error: RunHostError) -> Error {
    match error {
        RunHostError::Unavailable => typed("chat_host_unavailable", "Chat host is not running"),
        RunHostError::Rejected { message } => typed("chat_launch_rejected", &message),
        RunHostError::Unsupported => typed("chat_launch_failed", "This host cannot start a chat."),
        RunHostError::Storage { message } | RunHostError::Pending { message } => {
            typed("chat_launch_failed", &message)
        }
    }
}

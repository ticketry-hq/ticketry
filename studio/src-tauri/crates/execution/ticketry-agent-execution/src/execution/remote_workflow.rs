//! An authenticated peer can end or continue an owned Workflow chat.
//! This receiver has no launch authority.

use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter,
    Statement,
};
use sha2::{Digest, Sha256};
use ticketry_board_sync::work_item_state_stamp;
use ticketry_entities::{
    agent_run, issue, issue_type, issue_type_transition, launch_binding, state,
};
use ticketry_launch::{compose_task_prompt, ChatHostSlot, Delivery, TaskPromptSource};
use ticketry_runs::{chat_cleanup_state, keyed_dispatch_state, work_item_id_forms, RunHostKind};
use ticketry_settings::{board_actor_for_mac, has_departed, local_board_actor};
use uuid::Uuid;

use super::{chat_run_standing::chat_run_standing, run_ending::end_chat};

pub use ticketry_work_management::{
    BoardWorkflowAction, BoardWorkflowOutcome, BoardWorkflowRequest,
};

/// This method is called behind the same verified Board link as a launch.
/// It has no route from a browser, a provider agent, or an unauthenticated stream.
pub async fn receive_board_workflow_request(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    authenticated_mac_id: &str,
    request: BoardWorkflowRequest,
) -> Result<BoardWorkflowOutcome, &'static str> {
    let local = local_board_actor(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_destination_unavailable")?;
    if local.mac_id == authenticated_mac_id
        || has_departed(database, &local.mac_id)
            .await
            .map_err(storage)?
        || has_departed(database, authenticated_mac_id)
            .await
            .map_err(storage)?
    {
        return Err("workflow_peer_unavailable");
    }
    let peer = board_actor_for_mac(database, authenticated_mac_id)
        .await
        .map_err(storage)?
        .ok_or("workflow_peer_unavailable")?;
    if peer.person_id != compact(&request.person_id)? {
        return Err("workflow_person_mismatch");
    }

    apply_owned_workflow_request(database, chat, request, false).await
}

/// Local port for an authored Board move which pinned a chat on this Mac.
pub async fn apply_local_board_workflow_request(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    pinned_mac_id: &str,
    request: BoardWorkflowRequest,
) -> Result<BoardWorkflowOutcome, &'static str> {
    let local = local_board_actor(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_destination_unavailable")?;
    if local.mac_id != pinned_mac_id
        || has_departed(database, &local.mac_id)
            .await
            .map_err(storage)?
    {
        return Err("workflow_destination_unavailable");
    }
    if local.person_id != compact(&request.person_id)? {
        return Err("workflow_person_mismatch");
    }
    apply_owned_workflow_request(database, chat, request, true).await
}

async fn apply_owned_workflow_request(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    request: BoardWorkflowRequest,
    local_author: bool,
) -> Result<BoardWorkflowOutcome, &'static str> {
    let run_id = compact(&request.run_id)?;
    let run = ticketry_runs::workflow_runs()
        .filter(agent_run::Column::Id.eq(&run_id))
        .filter(agent_run::Column::IssueId.is_in(work_item_id_forms(&request.issue_id)))
        .filter(agent_run::Column::Host.eq(RunHostKind::T3_THREAD))
        .one(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_chat_not_owned")?;
    let key = delivery_key(&request, &request.policy_observation)?;
    let legacy_key = delivery_key(&request, &request.workflow_revision)?;

    if request.action == BoardWorkflowAction::End && chat_run_standing(chat, &run).await.is_ended()
    {
        if chat.host().is_none()
            && chat_cleanup_state(database, &run_id)
                .await
                .map_err(storage)?
                .is_some_and(|state| state != "confirmed")
        {
            return Err("previous_run_unconfirmed");
        }
        return Ok(BoardWorkflowOutcome::Ended);
    }
    if request.action == BoardWorkflowAction::Continue {
        let previous = match keyed_dispatch_state(database, &run_id, &key)
            .await
            .map_err(storage)?
        {
            Some(previous) => Some(previous),
            None => keyed_dispatch_state(database, &run_id, &legacy_key)
                .await
                .map_err(storage)?,
        };
        if let Some(previous) = previous {
            return match previous.as_str() {
                "accepted" => Ok(BoardWorkflowOutcome::Continued),
                "rejected" => Err("handoff_delivery_failed"),
                _ => Ok(BoardWorkflowOutcome::InFlight),
            };
        }
        if run.ended_at.is_some() || run.closed_at.is_some() {
            return Err("workflow_chat_ended");
        }
    }

    let (ticket, destination, binding) = admit_edge(database, &request, local_author).await?;
    match request.action {
        BoardWorkflowAction::End => {
            end_chat(database, chat, &run)
                .await
                .map_err(|error| error.code())?;
            Ok(BoardWorkflowOutcome::Ended)
        }
        BoardWorkflowAction::Continue => {
            let host = chat.host().ok_or("chat_host_unavailable")?;
            let module_id = ticket.module_id.as_deref().ok_or("module_not_found")?;
            let stage_skills: Vec<String> = serde_json::from_value(binding.stage_skills)
                .map_err(|_| "handoff_prompt_unavailable")?;
            let prompt = compose_task_prompt(
                database,
                TaskPromptSource {
                    task_id: &ticket.id,
                    module_id,
                    local_module_folder: run.cwd.as_deref().ok_or("module_folder_unusable")?,
                    state_name: Some(&destination.name),
                    workflow_prompt: &binding.prompt,
                    stage_skills: &stage_skills,
                    additional_user_input: None,
                    design_directory: run.design_dir.as_deref(),
                    design_directory_root: None,
                },
            )
            .await
            .map_err(|_| "handoff_prompt_unavailable")?;
            let key = claim_handoff(database, &run_id, &request, &key, &legacy_key).await?;
            match host
                .deliver(&run_id, &prompt, &key)
                .await
                .map_err(|_| "handoff_delivery_failed")?
            {
                Delivery::Sent => Ok(BoardWorkflowOutcome::Continued),
                Delivery::InFlight => Ok(BoardWorkflowOutcome::InFlight),
                Delivery::Rejected => Err("handoff_delivery_failed"),
            }
        }
    }
}

async fn admit_edge(
    database: &DatabaseConnection,
    request: &BoardWorkflowRequest,
    local_author: bool,
) -> Result<(issue::Model, state::Model, launch_binding::Model), &'static str> {
    let issue = issue::Entity::find_by_id(compact(&request.issue_id)?)
        .one(database)
        .await
        .map_err(storage)?
        .ok_or("work_item_not_found")?;
    let source = compact(&request.from_state_id)?;
    let target = compact(&request.destination_state_id)?;
    if issue.state_id.as_deref() != Some(source.as_str())
        || work_item_state_stamp(database, &issue.id)
            .await
            .map_err(storage)?
            != request.source_state_stamp
    {
        return Err("workflow_state_changed");
    }
    let kind = issue_type::Entity::find_by_id(&issue.issue_type_id)
        .one(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_state_changed")?;
    if local_author && kind.workflow_revision != request.workflow_revision {
        return Err("workflow_state_changed");
    }
    let edge = issue_type_transition::Entity::find()
        .filter(issue_type_transition::Column::IssueTypeId.eq(&kind.id))
        .filter(issue_type_transition::Column::FromStateId.eq(source))
        .filter(issue_type_transition::Column::ToStateId.eq(&target))
        .one(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_edge_unavailable")?;
    let binding = launch_binding::Entity::find()
        .filter(launch_binding::Column::IssueTypeId.eq(&kind.id))
        .filter(launch_binding::Column::StateId.eq(&target))
        .one(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_binding_unavailable")?;
    let state = state::Entity::find_by_id(target)
        .filter(state::Column::ProjectId.eq(&issue.project_id))
        .one(database)
        .await
        .map_err(storage)?
        .ok_or("workflow_state_changed")?;
    if state.group == "completed" || state.group == "cancelled" {
        return Err("workflow_edge_unavailable");
    }
    let valid = match request.action {
        BoardWorkflowAction::End => !edge.handoff,
        BoardWorkflowAction::Continue => edge.handoff,
    };
    if !binding.auto_start || !valid {
        return Err("workflow_edge_unavailable");
    }
    if request.policy_observation
        != BoardWorkflowRequest::observe_policy(&kind, &edge, &state, &binding)
    {
        return Err("workflow_state_changed");
    }
    Ok((issue, state, binding))
}

// The guarded move itself identifies delivery. Retrying with another
// invocation ID cannot redeliver the same edge, and revisiting the edge
// after another move produces a new revision and hence a new delivery.
fn delivery_key(
    request: &BoardWorkflowRequest,
    observed_policy: &impl serde::Serialize,
) -> Result<String, &'static str> {
    let identity = (
        compact(&request.issue_id)?,
        compact(&request.run_id)?,
        compact(&request.from_state_id)?,
        compact(&request.destination_state_id)?,
        &request.source_state_stamp,
        observed_policy,
        request.action,
    );
    let bytes = serde_json::to_vec(&identity).map_err(|_| "workflow_request_invalid")?;
    let mut digest = Sha256::new();
    digest.update(b"board-workflow\0");
    digest.update(bytes);
    Ok(format!("{:x}", digest.finalize()))
}

fn compact(id: &str) -> Result<String, &'static str> {
    Uuid::parse_str(id)
        .map(|value| value.simple().to_string())
        .map_err(|_| "workflow_request_invalid")
}

fn storage(_: impl std::fmt::Display) -> &'static str {
    "workflow_storage_failed"
}

// The source observation grants at most one destination through this run.
// Identical requests may resume the same keyed dispatch after a lost reply.
async fn claim_handoff(
    database: &DatabaseConnection,
    run_id: &str,
    request: &BoardWorkflowRequest,
    key: &str,
    legacy_key: &str,
) -> Result<String, &'static str> {
    let source_identity = serde_json::to_string(&(
        compact(&request.issue_id)?,
        compact(&request.from_state_id)?,
        &request.source_state_stamp,
    ))
    .map_err(|_| "workflow_request_invalid")?;
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_workflow_handoff_claims (run_id, source_identity, delivery_key)
         VALUES (?, ?, ?) ON CONFLICT (run_id, source_identity) DO NOTHING",
            [run_id.into(), source_identity.clone().into(), key.into()],
        ))
        .await
        .map_err(storage)?;
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT delivery_key FROM board_workflow_handoff_claims
         WHERE run_id = ? AND source_identity = ?",
            [run_id.into(), source_identity.into()],
        ))
        .await
        .map_err(storage)?
        .ok_or("workflow_storage_failed")?;
    let claimed: String = row.try_get("", "delivery_key").map_err(storage)?;
    if claimed != key && claimed != legacy_key {
        return Err("workflow_handoff_already_claimed");
    }
    Ok(claimed)
}

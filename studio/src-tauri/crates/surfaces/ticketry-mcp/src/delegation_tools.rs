//! `delegate_to_subtask` (CDN-4087): a ticket Chat parent hands one of its
//! own subtasks to a T3 child thread and gets the child's Chat run back.
//!
//! Every identity comes from the authenticated principal: the parent run, its
//! work item and project. The tool resolves the subtask inside that project,
//! refuses anything that is not an unarchived direct child of the parent's
//! work item, refuses a worktree before anything is reserved, and asks the
//! launch policy which provider the subtask runs on. The chat host then
//! checks the parent thread, reserves the subtask, sends T3's
//! `delegated_task.request`, verifies the child and binds its run. Workflow
//! states are never moved. Plain T3 delegation without a subtask is not this
//! tool's business and stays independent of Ticketry.

use schemars::JsonSchema;
use sea_orm::EntityTrait;
use serde::Deserialize;
use serde_json::{json, Value};
use ticketry_entities::agent_run;
use ticketry_launch::{DelegationReport, DelegationRequest};
use ticketry_work_management::{CallerScope, CommandError, LaunchPolicyRequest, WorkItem};

use super::{
    projection,
    public_id::public_id,
    scope,
    tool_surface::{ToolCall, TypedTool, TypedTools},
};

const CHAT_HOST: &str = "t3_thread";

pub(super) fn typed_tools() -> TypedTools {
    TypedTools::default().with(
        TypedTool::new(
            "delegate_to_subtask",
            "Delegate one existing subtask of your ticket to a T3 child thread and open the child's Chat on that subtask.\n\nOnly a ticket Chat run may call this, from a running turn. ``subtask`` is the UUID or key of a direct, unarchived child of your own ticket. ``brief`` is the child's instructions. ``client_request_id`` is your stable id for this request: call again with the same id and brief to learn how it ended (a ``pending`` answer means T3 has not shown the child yet), never with a new id for the same work. The child runs on your thread's provider and model; ``model`` may only repeat it. ``workspace`` is ``shared`` (your checkout); ``worktree`` is refused.\n\nReturns ``{ok, state: \"launched\"|\"pending\", target_id, target_key, agent_run_id, command_id, delegated_task_id, child_thread_id}``, or ``{ok: false, error, detail}``. Neither ticket's workflow state changes. To delegate work that is not a subtask, use T3's own delegation instead.",
            delegate_to_subtask,
        )
        .run_only(),
    )
}

// Field doc comments would publish as schema descriptions, so these
// parameter types keep plain comments.

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Delegation {
    subtask: String,
    brief: String,
    client_request_id: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    workspace: Option<Workspace>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Workspace {
    Shared,
    Worktree,
}

fn refusal(target: Option<&WorkItem>, error: &str, detail: impl Into<String>) -> Value {
    json!({
        "ok": false,
        "target_id": target.map(|task| public_id(&task.id)),
        "error": error,
        "detail": detail.into(),
    })
}

fn same_id(left: &str, right: &str) -> bool {
    left.replace('-', "") == right.replace('-', "")
}

async fn delegate_to_subtask(call: ToolCall, input: Delegation) -> Result<Value, CommandError> {
    let principal = &call.principal;
    if principal.is_global() {
        return Ok(refusal(None, "caller_run_unbound", "Only a ticket Chat run can delegate."));
    }
    for (field, value) in [
        ("subtask", &input.subtask),
        ("brief", &input.brief),
        ("client_request_id", &input.client_request_id),
    ] {
        if value.trim().is_empty() {
            return Err(CommandError::Validation {
                message: format!("{field} must not be blank."),
                field: Some(field),
            });
        }
    }
    let caller = agent_run::Entity::find_by_id(&principal.agent_run_id)
        .one(&call.database)
        .await?;
    let Some(caller) = caller.filter(|run| run.host == CHAT_HOST) else {
        return Ok(refusal(None, "parent_not_chat", "Only a ticket Chat run can delegate."));
    };
    if principal.scope != "task" || caller.scope != "task" {
        return Ok(refusal(None, "parent_not_ticket_chat", "Only a ticket Chat run can delegate."));
    }
    if caller.ended_at.is_some() || caller.closed_at.is_some() {
        return Ok(refusal(None, "parent_inactive", "The calling run has ended."));
    }
    let target = scope::task(&call.database, principal, input.subtask.trim()).await?;
    let target_ref = Some(&target);
    if target.is_archived {
        return Ok(refusal(target_ref, "subtask_archived", "The subtask is archived."));
    }
    let is_child = target
        .parent_id
        .as_deref()
        .is_some_and(|parent| same_id(parent, &principal.issue_id));
    if !is_child || same_id(&target.id, &principal.issue_id) {
        return Ok(refusal(
            target_ref,
            "not_a_subtask",
            "Only a direct subtask of your own ticket can be delegated.",
        ));
    }
    if input.workspace == Some(Workspace::Worktree) {
        return Ok(refusal(
            target_ref,
            "workspace_not_supported",
            "A delegated child shares the parent's checkout; T3 cannot start it in a worktree.",
        ));
    }
    let decision = call
        .launch_policy
        .resolve(LaunchPolicyRequest {
            task_id: target.id.clone(),
            destination_state_id: None,
            provider_override: None,
            caller_scope: CallerScope::Interactive,
            idempotency_key: format!("delegation:{}:{}", principal.agent_run_id, input.client_request_id),
            handoff: false,
            host: Some(CHAT_HOST.to_owned()),
        })
        .await;
    let decision = match decision {
        Ok(decision) => decision,
        Err(error) => return Ok(refusal(target_ref, error.code(), error.to_string())),
    };
    let Some(host) = call.chat_host.host() else {
        return Ok(refusal(target_ref, "chat_host_unavailable", "The chat host is not running."));
    };
    let parent_key = projection::resolve_task(&call.database, &principal.issue_id)
        .await
        .map(|parent| parent.key)
        .unwrap_or_else(|| public_id(&principal.issue_id));
    let request = DelegationRequest {
        parent_agent_run_id: principal.agent_run_id.clone(),
        parent_issue_id: principal.issue_id.clone(),
        parent_key,
        project_id: principal.project_id.clone(),
        target_issue_id: target.id.clone(),
        target_key: target.key.clone(),
        brief: input.brief,
        client_request_id: input.client_request_id,
        model: input.model.map(|model| model.trim().to_owned()).filter(|m| !m.is_empty()),
        policy_provider: decision.provider,
    };
    Ok(match host.delegate(request).await {
        Ok(report) => launched(&target, report),
        Err(refused) => refusal(target_ref, refused.code, refused.message),
    })
}

fn launched(target: &WorkItem, report: DelegationReport) -> Value {
    json!({
        "ok": true,
        "state": report.state.as_str(),
        "target_id": public_id(&target.id),
        "target_key": target.key,
        "agent_run_id": report.agent_run_id,
        "command_id": report.command_id,
        "delegated_task_id": report.delegated_task_id,
        "child_thread_id": report.child_thread_id,
    })
}

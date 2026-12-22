//! `delegated_task.request`, the one T3 operation a ticket Chat parent uses
//! to hand a subtask to a child thread (CDN-4086, recorded in
//! `snapshots/delegation-0.1.14.json`).
//!
//! T3 0.1.14 replaces `createdBy` with `"user"` on the WebSocket path, so
//! the agent is named in the task text instead. `completionWake` is always
//! `"always"`. The reply is only `{sequence}`; a sequence is no identity.
//! T3 derives the task, child thread and first message ids from the command
//! id alone, so every id below is known before sending and a resend of the
//! same command is answered with the same reply.

use serde_json::{json, Value};

use crate::orchestration_commands::{OrchestrationCommand, DISPATCH_COMMAND};
use crate::thread_route::encode_component;

/// Prefixes the brief so the child and the person can see who sent it.
pub(crate) const DELEGATION_BANNER: &str = "[Delegated by the parent agent in Ticketry]";

/// What a parent's delegation sends. The selection and modes are the
/// parent thread's own; a child is never given a broader mode.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DelegatedTask {
    pub(crate) command_id: String,
    pub(crate) parent_thread_id: String,
    pub(crate) parent_run_id: String,
    pub(crate) parent_node_id: String,
    pub(crate) task: String,
    pub(crate) model_selection: Value,
    pub(crate) runtime_mode: String,
    pub(crate) interaction_mode: String,
}

impl DelegatedTask {
    /// The parent's delegated-task node T3 makes for this command.
    pub(crate) fn task_id(&self) -> String {
        format!("node:delegated-task:{}", encode_component(&self.command_id))
    }

    /// The child thread T3 makes for this command.
    pub(crate) fn child_thread_id(&self) -> String {
        format!("thread:delegated-task:{}", encode_component(&self.command_id))
    }

    /// The child's first and only user message.
    pub(crate) fn message_id(&self) -> String {
        format!("message:delegated-task:{}", encode_component(&self.command_id))
    }

    /// The task a journaled payload sends.
    pub(crate) fn from_payload(payload: &Value) -> Option<Self> {
        let text = |key: &str| payload[key].as_str().map(str::to_owned);
        Some(Self {
            command_id: text("commandId")?,
            parent_thread_id: text("parentThreadId")?,
            parent_run_id: text("parentRunId")?,
            parent_node_id: text("parentNodeId")?,
            task: text("task")?,
            model_selection: payload.get("modelSelection")?.clone(),
            runtime_mode: text("runtimeMode")?,
            interaction_mode: text("interactionMode")?,
        })
    }

    pub(crate) fn command(&self) -> OrchestrationCommand {
        OrchestrationCommand {
            tag: DISPATCH_COMMAND,
            payload: json!({
                "type": "delegated_task.request",
                "commandId": self.command_id,
                "createdBy": "agent",
                "creationSource": "server",
                "parentThreadId": self.parent_thread_id,
                "parentRunId": self.parent_run_id,
                "parentNodeId": self.parent_node_id,
                "completionWake": "always",
                "task": self.task,
                "modelSelection": self.model_selection,
                "runtimeMode": self.runtime_mode,
                "interactionMode": self.interaction_mode,
            }),
        }
    }
}

/// The task text: the banner, who asked and for which subtask, then the
/// parent's brief.
pub(crate) fn delegation_task_text(parent_key: &str, subtask_key: &str, brief: &str) -> String {
    format!(
        "{DELEGATION_BANNER} The agent working on {parent_key} delegated subtask \
         {subtask_key} to you.\n\n{brief}"
    )
}

#[cfg(test)]
#[path = "delegation_commands_tests.rs"]
mod tests;

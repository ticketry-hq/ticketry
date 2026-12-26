//! Typed builders for the orchestration commands Phase 2 sends. Every id is
//! supplied by the caller, which saves it before sending so a retry reuses it.
//!
//! Shapes are the Phase 0 recordings (protocol.md §4.1, §4.3, §4.4):
//! `orchestration.launchThread` with `workspaceStrategy: existing_worktree`
//! and `runtimeMode: approval-required`; `message.dispatch` with `createdBy`,
//! `creationSource: "server"` and `dispatchMode: start_immediately` (each was
//! a recorded `Die` when missing); and `run.interrupt`. `thread.archive` and
//! `thread.delete` are never built. The thread snapshot read is
//! [`crate::thread_snapshot`]'s HTTP route.
//!
//! Phase 3 adds `thread.create` (D-4), recorded in
//! `.scratch/t3-chat-host/phase-3/probe/frames.ndjson`: a ticket thread is
//! created in its worktree with the run's server switched on for it alone,
//! and its first message follows as `message.dispatch`. Conversations keep
//! asking for approval; ticket runs run in `auto` mode.
#![allow(dead_code)]

use serde_json::{json, Value};

use crate::model_selection::ModelSelection;

pub(crate) const LAUNCH_THREAD: &str = "orchestration.launchThread";
pub(crate) const DISPATCH_COMMAND: &str = "orchestration.dispatchCommand";

/// How freely the thread's agent may act.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuntimeMode {
    /// Conversations: the person approves each action.
    ApprovalRequired,
    /// Ticket runs.
    Auto,
}

impl RuntimeMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ApprovalRequired => "approval-required",
            Self::Auto => "auto",
        }
    }
}

/// One command ready for [`crate::rpc_connection::RpcConnection::call`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OrchestrationCommand {
    pub(crate) tag: &'static str,
    pub(crate) payload: Value,
}

/// The provider a thread runs on; `as_str` names both T3's driver and that
/// driver's default instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderInstance {
    ClaudeAgent,
    Codex,
    Antigravity,
}

impl ProviderInstance {
    /// The provider's name in messages.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::ClaudeAgent => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    /// The model option T3 takes the effort in.
    pub(crate) fn effort_option(self) -> &'static str {
        match self {
            Self::ClaudeAgent => "effort",
            Self::Codex => "reasoningEffort",
            Self::Antigravity => "thought_level",
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeAgent => "claudeAgent",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaunchThread<'a> {
    pub(crate) command_id: &'a str,
    pub(crate) thread_id: &'a str,
    pub(crate) project_id: &'a str,
    pub(crate) title: &'a str,
    /// T3 replaces `title` with one it makes from the first message.
    pub(crate) generate_title: bool,
    /// The T3 provider instance, as `provider_account` picked it.
    pub(crate) instance_id: &'a str,
    pub(crate) model: &'a str,
    pub(crate) runtime_mode: RuntimeMode,
    pub(crate) worktree_path: &'a str,
    /// The first message, `(message id, text)`; optional on the wire.
    pub(crate) initial_message: Option<(&'a str, &'a str)>,
}

pub(crate) fn launch_thread(launch: &LaunchThread<'_>) -> OrchestrationCommand {
    let mut payload = json!({
        "commandId": launch.command_id,
        "threadId": launch.thread_id,
        "projectId": launch.project_id,
        "title": launch.title,
        "modelSelection": {"instanceId": launch.instance_id, "model": launch.model},
        "runtimeMode": launch.runtime_mode.as_str(),
        "interactionMode": "default",
        "workspaceStrategy": {"type": "existing_worktree", "worktreePath": launch.worktree_path},
    });
    if launch.generate_title {
        payload["generateTitle"] = json!(true);
    }
    if let Some((message_id, text)) = launch.initial_message {
        payload["initialMessage"] =
            json!({"messageId": message_id, "text": text, "attachments": []});
    }
    OrchestrationCommand {
        tag: LAUNCH_THREAD,
        payload,
    }
}

/// A ticket thread: created in the task worktree on its branch, with the
/// run's MCP server switched on for this thread only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CreateThread<'a> {
    pub(crate) command_id: &'a str,
    pub(crate) thread_id: &'a str,
    pub(crate) project_id: &'a str,
    pub(crate) title: &'a str,
    pub(crate) selection: &'a ModelSelection,
    pub(crate) runtime_mode: RuntimeMode,
    pub(crate) branch: &'a str,
    pub(crate) worktree_path: &'a str,
    pub(crate) run_server: &'a str,
}

pub(crate) fn create_thread(create: &CreateThread<'_>) -> OrchestrationCommand {
    OrchestrationCommand {
        tag: DISPATCH_COMMAND,
        payload: json!({
            "commandId": create.command_id,
            "type": "thread.create",
            "createdBy": "user",
            "creationSource": "server",
            "threadId": create.thread_id,
            "projectId": create.project_id,
            "title": create.title,
            "modelSelection": create.selection.to_value(),
            "runtimeMode": create.runtime_mode.as_str(),
            "interactionMode": "default",
            "branch": create.branch,
            "worktreePath": create.worktree_path,
            "toolOverrides": {"mcpServers": {create.run_server: true}},
        }),
    }
}

/// Switches one MCP server on or off for one thread.
pub(crate) fn set_tool_override(
    command_id: &str,
    thread_id: &str,
    server: &str,
    enabled: bool,
) -> OrchestrationCommand {
    OrchestrationCommand {
        tag: DISPATCH_COMMAND,
        payload: json!({
            "type": "thread.tool-overrides.set",
            "commandId": command_id,
            "threadId": thread_id,
            "toolOverrides": {"mcpServers": {server: enabled}},
        }),
    }
}

pub(crate) fn dispatch_message(
    command_id: &str,
    thread_id: &str,
    message_id: &str,
    text: &str,
) -> OrchestrationCommand {
    OrchestrationCommand {
        tag: DISPATCH_COMMAND,
        payload: json!({
            "commandId": command_id,
            "type": "message.dispatch",
            "createdBy": "user",
            "creationSource": "server",
            "threadId": thread_id,
            "attachments": [],
            "messageId": message_id,
            "text": text,
            "dispatchMode": {"type": "start_immediately"},
        }),
    }
}

pub(crate) fn interrupt_run(
    command_id: &str,
    thread_id: &str,
    run_id: &str,
    reason: &str,
) -> OrchestrationCommand {
    OrchestrationCommand {
        tag: DISPATCH_COMMAND,
        payload: json!({
            "commandId": command_id,
            "type": "run.interrupt",
            "threadId": thread_id,
            "runId": run_id,
            "reason": reason,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOP: &str = include_str!(
        "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/stop.ndjson"
    );
    const FOLDER: &str = include_str!(
        "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/0b-folder.ndjson"
    );

    fn frame(text: &str, line: usize) -> Value {
        let entry: Value = serde_json::from_str(text.lines().nth(line - 1).unwrap()).unwrap();
        entry["frame"].clone()
    }

    #[test]
    fn message_dispatch_matches_the_accepted_recording() {
        let recorded = frame(STOP, 75);
        let payload = &recorded["payload"];
        let built = dispatch_message(
            payload["commandId"].as_str().unwrap(),
            "th-two",
            "m2-a",
            "Reply ONE.",
        );
        assert_eq!(built.tag, recorded["tag"]);
        assert_eq!(&built.payload, payload);
    }

    #[test]
    fn run_interrupt_matches_the_accepted_recording() {
        let recorded = frame(STOP, 51);
        let payload = &recorded["payload"];
        let built = interrupt_run(
            payload["commandId"].as_str().unwrap(),
            "th-int2",
            "run:thread:th-int2:ordinal:1",
            "probe",
        );
        assert_eq!(built.tag, recorded["tag"]);
        assert_eq!(&built.payload, payload);
    }

    #[test]
    fn launch_thread_matches_the_existing_worktree_recording() {
        let recorded = frame(FOLDER, 14);
        let payload = &recorded["payload"];
        let built = launch_thread(&LaunchThread {
            command_id: "cmd-f-existing-wt",
            thread_id: "f-existing-wt",
            project_id: payload["projectId"].as_str().unwrap(),
            title: "PROBE f-existing-wt",
            generate_title: false,
            instance_id: ProviderInstance::ClaudeAgent.as_str(),
            model: "claude-haiku-5-5",
            runtime_mode: RuntimeMode::ApprovalRequired,
            worktree_path: payload["workspaceStrategy"]["worktreePath"]
                .as_str()
                .unwrap(),
            initial_message: Some((
                "msg-f-existing-wt",
                payload["initialMessage"]["text"].as_str().unwrap(),
            )),
        });
        assert_eq!(built.tag, recorded["tag"]);
        // The probe ran full-access; Ticketry always asks for approval.
        let mut expected = payload.clone();
        expected["runtimeMode"] = json!("approval-required");
        assert_eq!(built.payload, expected);
    }

    const PHASE_3: &str =
        include_str!("../../../../../../.scratch/t3-chat-host/phase-3/probe/frames.ndjson");

    #[test]
    fn thread_create_matches_the_phase_3_recording() {
        let recorded = frame(PHASE_3, 35);
        let payload = &recorded["payload"];
        let selection = crate::model_selection::model_selection(
            "claude",
            Some("claude-haiku-5-5"),
            Some("low"),
        )
        .unwrap();
        let built = create_thread(&CreateThread {
            command_id: "p3-cmd-create-2",
            thread_id: "p3-thread-2",
            project_id: payload["projectId"].as_str().unwrap(),
            title: "P3-2 \u{b7} Auto mode",
            selection: &selection,
            runtime_mode: RuntimeMode::Auto,
            branch: "ticket/P3-1",
            worktree_path: payload["worktreePath"].as_str().unwrap(),
            run_server: "ticketry-r901",
        });
        assert_eq!(built.tag, recorded["tag"]);
        assert_eq!(&built.payload, payload);
    }

    #[test]
    fn switching_a_server_off_matches_the_phase_3_recording() {
        let recorded = frame(PHASE_3, 53);
        let built = set_tool_override("p3-cmd-tools-off-1", "p3-thread-1", "ticketry-r901", false);
        assert_eq!(built.tag, recorded["tag"]);
        assert_eq!(built.payload, recorded["payload"]);
    }

    #[test]
    fn a_launch_without_a_first_message_leaves_it_out() {
        let built = launch_thread(&LaunchThread {
            command_id: "c",
            thread_id: "t",
            project_id: "p",
            title: "x",
            generate_title: true,
            instance_id: ProviderInstance::Codex.as_str(),
            model: "m",
            runtime_mode: RuntimeMode::Auto,
            worktree_path: "/w",
            initial_message: None,
        });
        assert!(built.payload.get("initialMessage").is_none());
        assert_eq!(built.payload["runtimeMode"], "auto");
        assert_eq!(built.payload["generateTitle"], true);
    }

    #[test]
    fn codex_is_named_as_its_instance() {
        assert_eq!(ProviderInstance::Codex.as_str(), "codex");
        assert_eq!(ProviderInstance::ClaudeAgent.as_str(), "claudeAgent");
    }
}

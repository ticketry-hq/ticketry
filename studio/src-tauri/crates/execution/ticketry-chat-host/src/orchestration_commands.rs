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
//! The launch slice (S3) is the first sender; S2 builds and tests the shapes.
#![allow(dead_code)]

use serde_json::{json, Value};

pub(crate) const LAUNCH_THREAD: &str = "orchestration.launchThread";
pub(crate) const DISPATCH_COMMAND: &str = "orchestration.dispatchCommand";
const RUNTIME_MODE: &str = "approval-required";

/// One command ready for [`crate::rpc_connection::RpcConnection::call`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OrchestrationCommand {
    pub(crate) tag: &'static str,
    pub(crate) payload: Value,
}

/// The provider instance a thread runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderInstance {
    ClaudeAgent,
    Codex,
}

impl ProviderInstance {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeAgent => "claudeAgent",
            Self::Codex => "codex",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaunchThread<'a> {
    pub(crate) command_id: &'a str,
    pub(crate) thread_id: &'a str,
    pub(crate) message_id: &'a str,
    pub(crate) project_id: &'a str,
    pub(crate) title: &'a str,
    pub(crate) provider: ProviderInstance,
    pub(crate) model: &'a str,
    pub(crate) worktree_path: &'a str,
    pub(crate) text: &'a str,
}

pub(crate) fn launch_thread(launch: &LaunchThread<'_>) -> OrchestrationCommand {
    OrchestrationCommand {
        tag: LAUNCH_THREAD,
        payload: json!({
            "commandId": launch.command_id,
            "threadId": launch.thread_id,
            "projectId": launch.project_id,
            "title": launch.title,
            "modelSelection": {"instanceId": launch.provider.as_str(), "model": launch.model},
            "runtimeMode": RUNTIME_MODE,
            "interactionMode": "default",
            "workspaceStrategy": {"type": "existing_worktree", "worktreePath": launch.worktree_path},
            "initialMessage": {"messageId": launch.message_id, "text": launch.text, "attachments": []},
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
            message_id: "msg-f-existing-wt",
            project_id: payload["projectId"].as_str().unwrap(),
            title: "PROBE f-existing-wt",
            provider: ProviderInstance::ClaudeAgent,
            model: "claude-haiku-5-5",
            worktree_path: payload["workspaceStrategy"]["worktreePath"]
                .as_str()
                .unwrap(),
            text: payload["initialMessage"]["text"].as_str().unwrap(),
        });
        assert_eq!(built.tag, recorded["tag"]);
        // The probe ran full-access; Ticketry always asks for approval.
        let mut expected = payload.clone();
        expected["runtimeMode"] = json!("approval-required");
        assert_eq!(built.payload, expected);
    }

    #[test]
    fn codex_is_named_as_its_instance() {
        assert_eq!(ProviderInstance::Codex.as_str(), "codex");
        assert_eq!(ProviderInstance::ClaudeAgent.as_str(), "claudeAgent");
    }
}

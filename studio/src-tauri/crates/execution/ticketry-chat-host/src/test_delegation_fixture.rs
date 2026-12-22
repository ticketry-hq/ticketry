//! The CDN-4086 recording: a real `delegated_task.request` and the parent
//! and child projections T3 0.1.14 answered with.

use serde_json::Value;

use crate::delegation_commands::DelegatedTask;

const RECORDED: &str = include_str!(
    "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/snapshots/delegation-0.1.14.json"
);

pub(crate) fn recorded() -> Value {
    serde_json::from_str(RECORDED).unwrap()
}

/// The recorded parent projection once the child had started.
pub(crate) fn recorded_parent() -> Value {
    recorded()["parent"]["projection"].clone()
}

/// The recorded parent projection before the request was sent.
pub(crate) fn recorded_before() -> Value {
    recorded()["before"]["projection"].clone()
}

pub(crate) fn recorded_child() -> Value {
    recorded()["child"]["projection"].clone()
}

pub(crate) fn recorded_task() -> DelegatedTask {
    let request = recorded()["request"].clone();
    let text = |key: &str| request[key].as_str().unwrap().to_owned();
    DelegatedTask {
        command_id: text("commandId"),
        parent_thread_id: text("parentThreadId"),
        parent_run_id: text("parentRunId"),
        parent_node_id: text("parentNodeId"),
        task: text("task"),
        model_selection: request["modelSelection"].clone(),
        runtime_mode: text("runtimeMode"),
        interaction_mode: text("interactionMode"),
    }
}

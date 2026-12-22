//! The delegation half of the fake T3: `delegated_task.request` adds the
//! parent's subagent row and starts the child thread in the shape t3@0.1.14
//! recorded in `snapshots/delegation-0.1.14.json`. A repeat of a command id
//! is answered with its first reply and changes nothing. A parent run that
//! is not running is refused as T3 refuses it. Switches make it refuse every
//! request, lose the reply, hold the child back, or start a child whose
//! prompt is not the one sent.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::{ChatAnswer, ChatFake};
use crate::orchestration_commands::DISPATCH_COMMAND;
use crate::thread_route::encode_component;

#[derive(Default)]
pub(crate) struct DelegationFake {
    /// Every request T3 received, applied or not.
    pub(crate) received: AtomicUsize,
    pub(crate) refuse: AtomicBool,
    /// Applies the request and drops the socket before answering.
    pub(crate) drop_reply: AtomicBool,
    /// The parent row names the child, but the child thread is not shown.
    pub(crate) hold_child: AtomicBool,
    /// The child's prompt differs from the task sent.
    pub(crate) contradict: AtomicBool,
    /// The child threads held back by `hold_child`.
    held: Mutex<HashMap<String, Value>>,
    /// The sequence each command id was first answered with.
    answered: Mutex<HashMap<String, usize>>,
}

impl DelegationFake {
    pub(crate) fn answer(&self, chat: &ChatFake, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        if (tag, payload["type"].as_str()) != (DISPATCH_COMMAND, Some("delegated_task.request")) {
            return None;
        }
        self.received.fetch_add(1, Ordering::SeqCst);
        if self.refuse.load(Ordering::SeqCst) {
            return Some(ChatAnswer::Refuse("Delegation is not allowed here.".into()));
        }
        let command = payload["commandId"].as_str().unwrap_or_default().to_owned();
        if let Some(sequence) = self.answered.lock().unwrap().get(&command) {
            return Some(self.reply(*sequence));
        }
        let parent_id = payload["parentThreadId"].as_str().unwrap_or_default();
        let mut threads = chat.threads.lock().unwrap();
        let Some(parent) = threads.get_mut(parent_id) else {
            return Some(ChatAnswer::Refuse(format!("Thread {parent_id} not found.")));
        };
        let running = parent["runs"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|run| run["id"] == payload["parentRunId"] && run["status"] == "running");
        if !running {
            return Some(ChatAnswer::Refuse(format!(
                "Run {} is not part of active run.",
                payload["parentRunId"]
            )));
        }
        let ids = Ids::of(&command);
        let project = parent["thread"]["projectId"].clone();
        let row = json!({
            "id": ids.task, "threadId": parent_id, "runId": payload["parentRunId"],
            "parentNodeId": payload["parentNodeId"], "origin": "app_owned",
            "createdBy": "user", "providerInstanceId": payload["modelSelection"]["instanceId"],
            "childThreadId": ids.child, "prompt": payload["task"],
            "modelSelection": payload["modelSelection"], "completionWake": "always",
            "status": "running",
        });
        match parent["subagents"].as_array_mut() {
            Some(rows) => rows.push(row),
            None => parent["subagents"] = json!([row]),
        }
        let child = self.child(payload, &ids, project);
        if self.hold_child.load(Ordering::SeqCst) {
            self.held.lock().unwrap().insert(ids.child.clone(), child);
        } else {
            threads.insert(ids.child.clone(), child);
        }
        drop(threads);
        let sequence = chat.next_sequence();
        self.answered.lock().unwrap().insert(command, sequence);
        if self.drop_reply.load(Ordering::SeqCst) {
            return Some(ChatAnswer::Drop);
        }
        Some(self.reply(sequence))
    }

    fn reply(&self, sequence: usize) -> ChatAnswer {
        ChatAnswer::Reply(json!({"sequence": sequence}))
    }

    fn child(&self, payload: &Value, ids: &Ids, project: Value) -> Value {
        let parent_id = &payload["parentThreadId"];
        let text = if self.contradict.load(Ordering::SeqCst) {
            json!("another brief")
        } else {
            payload["task"].clone()
        };
        json!({
            "thread": {
                "id": ids.child, "projectId": project, "title": payload["task"],
                "modelSelection": payload["modelSelection"],
                "runtimeMode": payload["runtimeMode"],
                "interactionMode": payload["interactionMode"],
                "lineage": {"parentThreadId": parent_id, "relationshipToParent": "subagent",
                            "rootThreadId": parent_id},
                "forkedFrom": {"type": "node", "nodeId": ids.task},
                "createdAt": "2026-12-21T04:42:10.303Z", "archivedAt": null,
                "settledOverride": null, "settledAt": null,
            },
            "runs": [{"id": ids.run, "threadId": ids.child, "ordinal": 1,
                      "userMessageId": ids.message, "status": "starting",
                      "requestedAt": "2026-12-21T04:42:10.315Z"}],
            "subagents": [],
            "messages": [{"id": ids.message, "role": "user", "senderThreadId": parent_id,
                          "runId": ids.run, "text": text}],
            "contextTransfers": [{"type": "subagent_spawn", "sourceThreadId": parent_id,
                                  "targetThreadId": ids.child, "targetRunId": ids.run}],
        })
    }

    /// Shows the children `hold_child` held back.
    pub(crate) fn release(&self, chat: &ChatFake) {
        let held: Vec<(String, Value)> = self.held.lock().unwrap().drain().collect();
        let mut threads = chat.threads.lock().unwrap();
        threads.extend(held);
    }
}

struct Ids {
    task: String,
    child: String,
    message: String,
    run: String,
}

impl Ids {
    fn of(command: &str) -> Self {
        let command = encode_component(command);
        let child = format!("thread:delegated-task:{command}");
        Self {
            task: format!("node:delegated-task:{command}"),
            run: format!("run:thread:{}:ordinal:1", encode_component(&child)),
            message: format!("message:delegated-task:{command}"),
            child,
        }
    }
}

/// A running parent thread on the CDN-4086 recording, as `id`.
pub(crate) fn running_parent(id: &str) -> Value {
    let mut parent = crate::test_delegation_fixture::recorded_before();
    let recorded_id = parent["thread"]["id"].as_str().unwrap().to_owned();
    let text = parent.to_string().replace(&recorded_id, id);
    parent = serde_json::from_str(&text).unwrap();
    parent["subagents"] = json!([]);
    parent
}

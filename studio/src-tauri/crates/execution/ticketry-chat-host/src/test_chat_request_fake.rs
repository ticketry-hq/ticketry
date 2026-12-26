//! The fake T3's `runtime-request.respond`: only a pending request takes an
//! answer, and a command id keeps its receipt, so sending it again answers
//! with the first outcome (as the t3@0.1.14 orchestrator does). Also the
//! Phase 0 chats, put on a fixture's thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::{ChatAnswer, ChatFake, ChatFixture};

const SNAPSHOTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/snapshots"
);

/// One recorded snapshot answer, whole.
pub(crate) fn recorded_answer(name: &str) -> Value {
    let body = std::fs::read(format!("{SNAPSHOTS}/{name}")).unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[derive(Default)]
pub(crate) struct RequestFake {
    /// How many answers arrived, repeats included.
    pub(crate) sent: AtomicUsize,
    /// The commands that closed a request.
    pub(crate) applied: Mutex<Vec<Value>>,
    /// Applies the answer and drops the socket before replying.
    pub(crate) drop_reply: AtomicBool,
    /// Closes every request, as someone at the Mac would, just before the
    /// next answer arrives.
    pub(crate) answered_first: AtomicBool,
    receipts: Mutex<HashMap<String, bool>>,
}

impl RequestFake {
    pub(crate) fn respond(&self, chat: &ChatFake, payload: &Value) -> ChatAnswer {
        self.sent.fetch_add(1, Ordering::SeqCst);
        let command_id = payload["commandId"].as_str().unwrap().to_owned();
        let receipt = self.receipts.lock().unwrap().get(&command_id).copied();
        let accepted = receipt.unwrap_or_else(|| {
            let accepted = self.close(chat, payload);
            self.receipts.lock().unwrap().insert(command_id, accepted);
            accepted
        });
        if !accepted {
            return ChatAnswer::Refuse("Failed to dispatch orchestration command.".into());
        }
        if self.drop_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"sequence": chat.next_sequence()}))
    }

    fn close(&self, chat: &ChatFake, payload: &Value) -> bool {
        let mut threads = chat.threads.lock().unwrap();
        let Some(thread) = threads.get_mut(payload["threadId"].as_str().unwrap()) else {
            return false;
        };
        let requests = thread["runtimeRequests"].as_array_mut().unwrap();
        if self.answered_first.swap(false, Ordering::SeqCst) {
            for request in requests.iter_mut() {
                resolve(request);
            }
        }
        let open = requests.iter_mut().find(|request| {
            request["id"] == payload["requestId"] && request["status"] == "pending"
        });
        let Some(request) = open else { return false };
        resolve(request);
        self.applied.lock().unwrap().push(payload.clone());
        true
    }
}

fn resolve(request: &mut Value) {
    request["status"] = json!("resolved");
    request["resolvedAt"] = json!("2026-12-08T00:00:00.000Z");
}

impl ChatFixture {
    /// A launched Conversation and its thread, showing the recorded chat
    /// `name`.
    pub(crate) async fn run_showing(&self, name: &str) -> (String, String) {
        let (run, thread) = self.launched_run("req-chat").await;
        let projection = recorded_answer(name)["projection"].clone();
        self.chat.edit_thread(&thread, |shown| *shown = projection);
        (run, thread)
    }

    /// A launched Conversation, its first turn running, and its thread.
    pub(crate) async fn launched_run(&self, client_request: &str) -> (String, String) {
        let prepared = self.prepare(client_request, "reply with ok").await.unwrap();
        self.launch(&prepared).await.unwrap();
        let run = prepared.effect.agent_run_id.clone();
        let thread = self
            .text(&format!(
                "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
            ))
            .await
            .unwrap();
        (run, thread)
    }
}

//! The rename half of the fake T3: `thread.metadata.update` sets a thread's
//! title and `titleRenamed`, and refuses a thread T3 does not hold, as
//! t3@0.1.14 answered in `frames/retitle.ndjson`. Switches make it refuse
//! every rename, answer as a T3 that does not know the command (a `Die`),
//! or lose the answer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::{ChatAnswer, ChatFake};
use crate::orchestration_commands::DISPATCH_COMMAND;

#[derive(Default)]
pub(crate) struct RetitleFake {
    /// Every rename payload T3 received, applied or not.
    pub(crate) received: Mutex<Vec<Value>>,
    pub(crate) refuse: AtomicBool,
    pub(crate) unknown_command: AtomicBool,
    /// Applies the rename and drops the socket before answering.
    pub(crate) drop_reply: AtomicBool,
}

impl RetitleFake {
    pub(crate) fn answer(&self, chat: &ChatFake, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        if (tag, payload["type"].as_str()) != (DISPATCH_COMMAND, Some("thread.metadata.update")) {
            return None;
        }
        self.received.lock().unwrap().push(payload.clone());
        if self.unknown_command.load(Ordering::SeqCst) {
            return Some(ChatAnswer::Die("Expected { readonly \"type\": \"thread.stop\" }".into()));
        }
        if self.refuse.load(Ordering::SeqCst) {
            return Some(ChatAnswer::Refuse("The thread is locked.".into()));
        }
        let thread_id = payload["threadId"].as_str().unwrap_or_default();
        let mut threads = chat.threads.lock().unwrap();
        let Some(thread) = threads.get_mut(thread_id) else {
            return Some(ChatAnswer::Refuse(format!(
                "No orchestration projection exists for thread {thread_id}."
            )));
        };
        thread["thread"]["title"] = payload["title"].clone();
        thread["thread"]["titleRenamed"] = json!(true);
        drop(threads);
        if self.drop_reply.load(Ordering::SeqCst) {
            return Some(ChatAnswer::Drop);
        }
        Some(ChatAnswer::Reply(json!({"sequence": chat.next_sequence()})))
    }
}

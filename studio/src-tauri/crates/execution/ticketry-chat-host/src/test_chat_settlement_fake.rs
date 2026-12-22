//! Settlement commands for the in-process T3 fake, based on
//! `frames/settle.ndjson`. Thread state and command receipts change together.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use chrono::{SecondsFormat, Utc};
use serde_json::{json, Value};

use super::{ChatAnswer, ChatFake};
use crate::orchestration_commands::DISPATCH_COMMAND;
use crate::thread_snapshot::RunStatus;

#[derive(Default)]
pub(crate) struct SettlementFake {
    /// A command lost before T3 applies it.
    pub(crate) lose_command: AtomicBool,
    /// A command applied by T3 whose reply is lost.
    pub(crate) drop_reply: AtomicBool,
    /// A command T3 accepts whose change its next read does not show yet.
    pub(crate) accept_unseen: AtomicBool,
    pub(crate) refuse_unsettle: Mutex<Option<String>>,
    receipts: Mutex<HashMap<String, Result<usize, String>>>,
}

impl SettlementFake {
    pub(crate) fn answer(&self, chat: &ChatFake, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        let kind = payload["type"].as_str()?;
        if tag != DISPATCH_COMMAND
            || !matches!(
                kind,
                "thread.settle" | "thread.auto-settle" | "thread.unsettle"
            )
        {
            return None;
        }
        if self.lose_command.load(Ordering::SeqCst) {
            return Some(ChatAnswer::Drop);
        }
        let settled = kind != "thread.unsettle";
        let thread_id = payload["threadId"].as_str().unwrap_or_default();
        let command_id = payload["commandId"].as_str().unwrap_or_default();
        let mut threads = chat.threads.lock().unwrap();
        let mut receipts = self.receipts.lock().unwrap();
        if let Some(receipt) = receipts.get(command_id) {
            return Some(match receipt {
                Ok(_) => answer_for(receipt),
                Err(detail) => ChatAnswer::PreviouslyRejected(format!(
                    "Command {command_id} was previously rejected: {detail}"
                )),
            });
        }
        let receipt = match threads.get_mut(thread_id) {
            None => Err(format!(
                "No orchestration projection exists for thread {thread_id}."
            )),
            Some(projection) => settlement_refusal(
                thread_id,
                projection,
                settled,
                &payload["expectedLatestRunId"],
            )
            .or_else(|| {
                if settled {
                    None
                } else {
                    self.refuse_unsettle.lock().unwrap().clone()
                }
            })
            .map_or_else(
                || {
                    if !self.accept_unseen.load(Ordering::SeqCst) {
                        apply(projection, settled);
                    }
                    Ok(chat.next_sequence())
                },
                Err,
            ),
        };
        let answer = if receipt.is_ok() && self.drop_reply.load(Ordering::SeqCst) {
            ChatAnswer::Drop
        } else {
            answer_for(&receipt)
        };
        receipts.insert(command_id.to_owned(), receipt);
        Some(answer)
    }

    pub(super) fn clear_receipts(&self) {
        self.receipts.lock().unwrap().clear();
    }
}

fn answer_for(receipt: &Result<usize, String>) -> ChatAnswer {
    match receipt {
        Ok(sequence) => ChatAnswer::Reply(json!({"sequence": sequence})),
        Err(detail) => ChatAnswer::DispatchRefusal(detail.clone()),
    }
}

fn settlement_refusal(
    thread_id: &str,
    projection: &Value,
    settled: bool,
    expected: &Value,
) -> Option<String> {
    if !projection["thread"]["archivedAt"].is_null() {
        return Some(format!("Thread {thread_id} is archived."));
    }
    if !settled {
        return None;
    }
    let runs = projection["runs"].as_array().unwrap();
    if let Some(expected) = expected.as_str() {
        if runs.last().and_then(|run| run["id"].as_str()) != Some(expected) {
            return Some("The thread received another run before settlement.".into());
        }
    }
    if projection["runtimeRequests"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|request| request["status"] == "pending")
    {
        return Some(format!(
            "Thread {thread_id} is waiting on an approval or question. Answer it before settling."
        ));
    }
    if runs
        .iter()
        .any(|run| run["status"] != "queued" && run_is_active(run))
    {
        return Some(format!(
            "Thread {thread_id} is still running. Stop it before settling."
        ));
    }
    if runs.iter().any(|run| run["status"] == "queued") {
        return Some(format!(
            "Thread {thread_id} has a queued message. Send it or remove it from the queue before settling."
        ));
    }
    None
}

pub(super) fn run_is_active(run: &Value) -> bool {
    !RunStatus::from(run["status"].as_str().unwrap_or_default().to_owned()).is_final()
}

pub(super) fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn apply(projection: &mut Value, settled: bool) {
    let thread = &mut projection["thread"];
    thread["settledOverride"] = json!(if settled { "settled" } else { "active" });
    thread["settledAt"] = if settled { json!(now()) } else { Value::Null };
    thread["unsettledAt"] = if settled { Value::Null } else { json!(now()) };
}

pub(super) fn reopen_on_message(projection: &mut Value) {
    let thread = &mut projection["thread"];
    if thread["settledOverride"] == "settled" {
        thread["settledOverride"] = Value::Null;
        thread["settledAt"] = Value::Null;
        thread["unsettledAt"] = json!(now());
    }
}

impl ChatFake {
    /// Applies a phone or automatic settlement change without a Ticketry command.
    pub(crate) fn apply_external_settlement(&self, thread_id: &str, settled: bool) {
        self.edit_thread(thread_id, |projection| apply(projection, settled));
    }
}

#[path = "test_chat_settlement_fake_tests.rs"]
mod tests;

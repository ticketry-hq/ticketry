//! A chat-capable fake T3 for the launch and recovery tests: it keeps threads
//! and projects in memory and answers `launchThread`, `message.dispatch` and
//! `run.interrupt` the way t3@0.1.14 did in Phase 0, with switches for a
//! refusal, a lost reply, a lost command and an unreadable thread. The fixture around it is
//! `test_chat_fixture.rs`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::child_threads::GET_THREAD_FAMILY;
use crate::orchestration_commands::{DISPATCH_COMMAND, LAUNCH_THREAD};

#[path = "test_chat_ticket_fake.rs"]
mod ticket;
pub(crate) use ticket::TicketFake;

#[path = "test_chat_retitle_fake.rs"]
mod retitle;
pub(crate) use retitle::RetitleFake;

#[path = "test_chat_settlement_fake.rs"]
mod settlement;
pub(crate) use settlement::SettlementFake;

#[path = "test_chat_delegation_fake.rs"]
mod delegation;
pub(crate) use delegation::{running_parent, DelegationFake};

#[path = "test_chat_shell_fake.rs"]
mod shell;

#[path = "test_chat_fixture.rs"]
mod fixture;
pub(crate) use fixture::ChatFixture;

pub(crate) enum ChatAnswer {
    Reply(Value),
    Refuse(String),
    DispatchRefusal(String),
    PreviouslyRejected(String),
    /// Applies the command and drops the socket before answering.
    Drop,
    /// A `Die` cause, as T3 answers a command it cannot decode.
    Die(String),
}

#[derive(Default)]
pub(crate) struct ChatFake {
    pub(crate) threads: Mutex<HashMap<String, Value>>,
    pub(crate) projects: Mutex<Vec<Value>>,
    pub(crate) refuse_launch: AtomicBool,
    pub(crate) drop_launch_reply: AtomicBool,
    pub(crate) drop_dispatch_reply: AtomicBool,
    /// A dispatch never reaches T3: counted, not applied, no answer.
    pub(crate) lose_dispatch: AtomicBool,
    pub(crate) unreadable: AtomicBool,
    /// The folder T3 reports instead of the one asked for.
    pub(crate) elsewhere: Mutex<Option<String>>,
    /// The first turn's status once launched; `running` unless set.
    pub(crate) turn_status: Mutex<Option<String>>,
    /// The status and raw body `project.create` answers instead of creating.
    pub(crate) project_answer: Mutex<Option<(u16, String)>>,
    /// Interrupts are counted and answered but leave the run as it was.
    pub(crate) ignore_interrupts: AtomicBool,
    /// Accepted interrupts that leave one thread running.
    pub(crate) ignore_interrupts_for: Mutex<Option<String>>,
    /// How long each thread read and shell snapshot takes.
    pub(crate) read_delay: Mutex<Option<std::time::Duration>>,
    /// A child `(thread, server)` the agent's turn starts as its next
    /// interrupt arrives, as a turn stopped late may still do.
    pub(crate) child_on_interrupt: Mutex<Option<(String, String)>>,
    pub(crate) launches: AtomicUsize,
    pub(crate) dispatches: AtomicUsize,
    pub(crate) interrupts: AtomicUsize,
    pub(crate) reads: AtomicUsize,
    pub(crate) ticket: TicketFake,
    pub(crate) retitle: RetitleFake,
    /// The shell snapshot answers 503 while the threads stay readable.
    pub(crate) shell_unreadable: AtomicBool,
    /// Forks and subagents per thread, for `getThreadFamily`.
    pub(crate) families: Mutex<HashMap<String, Vec<String>>>,
    pub(crate) settlement: SettlementFake,
    pub(crate) delegation: DelegationFake,
    sequence: AtomicUsize,
}

impl ChatFake {
    pub(crate) fn next_sequence(&self) -> usize {
        self.sequence.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(super) fn snapshot_sequence(&self) -> usize {
        self.sequence.load(Ordering::SeqCst)
    }

    pub(crate) fn answer(&self, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        if let Some(answer) = self.ticket.answer(self, tag, payload) {
            return Some(answer);
        }
        if let Some(answer) = self.retitle.answer(self, tag, payload) {
            return Some(answer);
        }
        if let Some(answer) = self.settlement.answer(self, tag, payload) {
            return Some(answer);
        }
        if let Some(answer) = self.delegation.answer(self, tag, payload) {
            return Some(answer);
        }
        match (tag, payload["type"].as_str()) {
            (LAUNCH_THREAD, _) => Some(self.launch(payload)),
            (GET_THREAD_FAMILY, _) => Some(self.family(payload)),
            (DISPATCH_COMMAND, Some("message.dispatch")) => Some(self.dispatch(payload)),
            (DISPATCH_COMMAND, Some("run.interrupt")) => Some(self.interrupt(payload)),
            _ => None,
        }
    }

    fn launch(&self, payload: &Value) -> ChatAnswer {
        self.launches.fetch_add(1, Ordering::SeqCst);
        if self.refuse_launch.load(Ordering::SeqCst) {
            return ChatAnswer::Refuse("The model is not available.".into());
        }
        let thread_id = payload["threadId"].as_str().unwrap_or_default().to_owned();
        let mut threads = self.threads.lock().unwrap();
        if threads.contains_key(&thread_id) {
            return ChatAnswer::Refuse("Thread already exists.".into());
        }
        let folder = self
            .elsewhere
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| payload["workspaceStrategy"]["worktreePath"].to_string());
        let folder = folder.trim_matches('"').to_owned();
        let status = self
            .turn_status
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| "running".into());
        let projection = json!({
            "thread": {"id": thread_id, "worktreePath": folder,
                       "createdAt": "2026-12-07T10:00:00.000Z",
                       "archivedAt": null, "settledOverride": null, "settledAt": null},
            "runs": [{"id": format!("run:thread:{thread_id}:ordinal:1"), "status": status,
                      "requestedAt": "2026-12-07T10:00:00.000Z",
                      "userMessageId": payload["initialMessage"]["messageId"]}],
            "messages": [{"id": payload["initialMessage"]["messageId"], "role": "user"}],
        });
        threads.insert(thread_id.clone(), projection.clone());
        let sequence = self.next_sequence();
        if self.drop_launch_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"threadId": thread_id, "projection": projection,
                                 "resumed": false, "sequence": sequence}))
    }

    fn dispatch(&self, payload: &Value) -> ChatAnswer {
        self.dispatches.fetch_add(1, Ordering::SeqCst);
        if self.lose_dispatch.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        let mut threads = self.threads.lock().unwrap();
        let Some(thread) = threads.get_mut(payload["threadId"].as_str().unwrap_or_default()) else {
            return ChatAnswer::Refuse("Thread not found.".into());
        };
        settlement::reopen_on_message(thread);
        let runs = thread["runs"].as_array_mut().unwrap();
        let thread_id = payload["threadId"].as_str().unwrap_or_default();
        let ordinal = runs.len() + 1;
        let status = if runs.iter().any(settlement::run_is_active) {
            "queued".into()
        } else {
            self.turn_status
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| "running".into())
        };
        let run_id = format!("run:thread:{thread_id}:ordinal:{ordinal}");
        runs.push(json!({"id": run_id, "ordinal": ordinal, "status": status,
                         "requestedAt": settlement::now(), "userMessageId": payload["messageId"]}));
        thread["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": payload["messageId"], "role": "user", "runId": run_id}));
        let sequence = self.next_sequence();
        if self.drop_dispatch_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"sequence": sequence}))
    }

    fn interrupt(&self, payload: &Value) -> ChatAnswer {
        self.interrupts.fetch_add(1, Ordering::SeqCst);
        let mut threads = self.threads.lock().unwrap();
        let thread_id = payload["threadId"].as_str().unwrap_or_default();
        let Some(thread) = threads.get_mut(thread_id) else {
            return ChatAnswer::Refuse("Thread not found.".into());
        };
        let runs = thread["runs"].as_array_mut().unwrap();
        let Some(run) = runs.iter_mut().find(|run| run["id"] == payload["runId"]) else {
            return ChatAnswer::DispatchRefusal(format!(
                "Run {} is not interruptible.",
                payload["runId"]
            ));
        };
        if !settlement::run_is_active(run) {
            let run_id = run["id"].as_str().unwrap_or_default();
            return ChatAnswer::DispatchRefusal(format!("Run {run_id} is not interruptible."));
        }
        let ignored = self.ignore_interrupts.load(Ordering::SeqCst)
            || self.ignore_interrupts_for.lock().unwrap().as_deref() == Some(thread_id);
        if !ignored {
            run["status"] = json!("interrupted");
            if payload["holdQueue"] == true {
                for queued in runs.iter_mut().filter(|run| run["status"] == "queued") {
                    queued["queueHeld"] = json!(true);
                }
            }
        }
        drop(threads);
        if let Some((child, server)) = self.child_on_interrupt.lock().unwrap().take() {
            self.add_child(&child, Some(&server));
        }
        ChatAnswer::Reply(json!({"sequence": self.next_sequence()}))
    }

    pub(crate) fn read_delay(&self) -> Option<std::time::Duration> {
        *self.read_delay.lock().unwrap()
    }

    pub(crate) fn thread(&self, id: &str) -> Response {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.unreadable.load(Ordering::SeqCst) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        match self.threads.lock().unwrap().get(id) {
            Some(projection) => {
                let sequence = self.snapshot_sequence();
                Json(json!({"snapshotSequence": sequence, "projection": projection}))
                    .into_response()
            }
            None => (
                StatusCode::NOT_FOUND,
                Json(json!({"code": "not_found", "reason": "thread_not_found"})),
            )
                .into_response(),
        }
    }

    pub(crate) fn projects(&self) -> Response {
        Json(json!({"projects": *self.projects.lock().unwrap()})).into_response()
    }

    pub(crate) fn mutate_project(&self, body: &Value) -> Response {
        if let Some((status, answer)) = self.project_answer.lock().unwrap().clone() {
            return (StatusCode::from_u16(status).unwrap(), answer).into_response();
        }
        self.projects.lock().unwrap().push(json!({
            "id": body["projectId"], "workspaceRoot": body["workspaceRoot"], "deletedAt": null,
        }));
        Json(json!({"sequence": self.next_sequence()})).into_response()
    }

    /// Changes a thread as T3 would, moving the snapshot sequence on.
    pub(crate) fn edit_thread(&self, thread_id: &str, edit: impl FnOnce(&mut Value)) {
        let mut threads = self.threads.lock().unwrap();
        edit(threads.get_mut(thread_id).unwrap());
        self.next_sequence();
    }

    /// Ends the thread's latest turn, as T3 does when the agent finishes.
    pub(crate) fn complete_turn(&self, thread_id: &str) {
        self.edit_thread(thread_id, |thread| {
            let turn = thread["runs"].as_array_mut().unwrap().last_mut().unwrap();
            turn["status"] = json!("completed");
        });
    }
}

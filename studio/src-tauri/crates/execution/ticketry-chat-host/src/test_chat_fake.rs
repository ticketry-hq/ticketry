//! A chat-capable fake T3 for the launch and recovery tests: it keeps threads
//! and projects in memory and answers `launchThread`, `message.dispatch` and
//! `run.interrupt` the way t3@0.1.14 did in Phase 0 (a message to a busy
//! thread waits as a queued run), with switches for a
//! refusal, a lost reply, a lost command and an unreadable thread. The fixture around it is
//! `test_chat_fixture.rs`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::child_threads::GET_THREAD_FAMILY;
use crate::orchestration_commands::{DISPATCH_COMMAND, LAUNCH_THREAD};

#[path = "test_chat_ticket_fake.rs"]
mod ticket;
pub(crate) use ticket::TicketFake;

#[path = "test_chat_request_fake.rs"]
mod request;
pub(crate) use request::{recorded_answer, RequestFake};

#[path = "test_chat_shell_fake.rs"]
mod shell;

#[path = "test_chat_fixture.rs"]
mod fixture;
pub(crate) use fixture::{ChatFixture, with_material};

pub(crate) enum ChatAnswer {
    Reply(Value),
    Refuse(String),
    /// Applies the command and drops the socket before answering.
    Drop,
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
    pub(crate) requests: RequestFake,
    /// The shell snapshot answers 503 while the threads stay readable.
    pub(crate) shell_unreadable: AtomicBool,
    /// Forks and subagents per thread, for `getThreadFamily`.
    pub(crate) families: Mutex<HashMap<String, Vec<String>>>,
    sequence: AtomicUsize,
}

impl ChatFake {
    pub(crate) fn next_sequence(&self) -> usize {
        self.sequence.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn answer(&self, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        if let Some(answer) = self.ticket.answer(self, tag, payload) {
            return Some(answer);
        }
        match (tag, payload["type"].as_str()) {
            (LAUNCH_THREAD, _) => Some(self.launch(payload)),
            (GET_THREAD_FAMILY, _) => Some(self.family(payload)),
            (DISPATCH_COMMAND, Some("message.dispatch")) => Some(self.dispatch(payload)),
            (DISPATCH_COMMAND, Some("run.interrupt")) => Some(self.interrupt(payload)),
            (DISPATCH_COMMAND, Some("runtime-request.respond")) => {
                Some(self.requests.respond(self, payload))
            }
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
        // Asked for a title, T3 marks the thread until it has made one.
        let naming = (payload["generateTitle"] == true).then(|| {
            json!({"requestId": payload["commandId"], "startedAt": "2026-12-07T10:00:00.000Z"})
        });
        let projection = json!({
            "thread": {"id": thread_id, "worktreePath": folder, "title": payload["title"],
                       "titleRegeneration": naming, "createdAt": "2026-12-07T10:00:00.000Z"},
            "runs": [{"id": format!("run:thread:{thread_id}:ordinal:1"), "status": status,
                      "requestedAt": "2026-12-07T10:00:00.000Z",
                      "userMessageId": payload["initialMessage"]["messageId"]}],
            "messages": [{"id": payload["initialMessage"]["messageId"], "role": "user"}],
        });
        threads.insert(thread_id.clone(), projection.clone());
        if self.drop_launch_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"threadId": thread_id, "projection": projection,
                                 "resumed": false, "sequence": self.next_sequence()}))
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
        thread["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": payload["messageId"], "role": "user",
                         "text": payload["text"], "createdBy": payload["createdBy"]}));
        // A created thread has no run until its first message starts one.
        let runs = thread["runs"].as_array_mut().unwrap();
        if runs.is_empty() {
            let thread_id = payload["threadId"].as_str().unwrap_or_default();
            let status = self
                .turn_status
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| "running".into());
            runs.push(json!({"id": format!("run:thread:{thread_id}:ordinal:1"),
                             "status": status, "requestedAt": "2026-12-07T10:00:00.000Z",
                             "userMessageId": payload["messageId"]}));
        } else if runs.iter().any(|run| run["status"] == "running") {
            let id = format!("run:queued:{}", runs.len() + 1);
            runs.push(json!({"id": id, "status": "queued",
                             "userMessageId": payload["messageId"]}));
        }
        if self.drop_dispatch_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"sequence": self.next_sequence()}))
    }

    fn interrupt(&self, payload: &Value) -> ChatAnswer {
        self.interrupts.fetch_add(1, Ordering::SeqCst);
        let mut threads = self.threads.lock().unwrap();
        let Some(thread) = threads.get_mut(payload["threadId"].as_str().unwrap_or_default()) else {
            return ChatAnswer::Refuse("Thread not found.".into());
        };
        let ignore = self.ignore_interrupts.load(Ordering::SeqCst);
        for run in thread["runs"].as_array_mut().unwrap() {
            if run["id"] == payload["runId"] && !ignore {
                run["status"] = json!("interrupted");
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
                let sequence = self.sequence.load(Ordering::SeqCst) + 1;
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

    /// The live projects; like T3's, the list leaves out deleted ones.
    pub(crate) fn projects(&self) -> Response {
        let mut projects = self.projects.lock().unwrap().clone();
        projects.retain(|project| project["deletedAt"].is_null());
        Json(json!({"projects": projects})).into_response()
    }

    /// Deletes `workspace_root`'s project the way T3 does: it leaves the list
    /// while its row, and so its id, stays.
    pub(crate) fn delete_project(&self, workspace_root: &str) {
        for project in self.projects.lock().unwrap().iter_mut() {
            if project["workspaceRoot"] == workspace_root {
                project["deletedAt"] = json!("2026-12-22T12:31:59.802Z");
            }
        }
    }

    pub(crate) fn mutate_project(&self, body: &Value) -> Response {
        if let Some((status, answer)) = self.project_answer.lock().unwrap().clone() {
            return (StatusCode::from_u16(status).unwrap(), answer).into_response();
        }
        // T3 takes an id once, deleted or not, and one live project per folder.
        // It answers both refusals alike (0.1.14 and 0.1.17).
        let mut projects = self.projects.lock().unwrap();
        let taken = projects.iter().any(|project| {
            project["id"] == body["projectId"]
                || (project["deletedAt"].is_null()
                    && project["workspaceRoot"] == body["workspaceRoot"])
        });
        if taken {
            let refusal = json!({"_tag": "EnvironmentRequestInvalidError",
                "code": "invalid_request", "reason": "invalid_command", "traceId": "trace"});
            return (StatusCode::BAD_REQUEST, Json(refusal)).into_response();
        }
        projects.push(json!({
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

    /// Ends the thread's first turn, as T3 does when the agent finishes.
    pub(crate) fn complete_turn(&self, thread_id: &str) {
        let mut threads = self.threads.lock().unwrap();
        let thread = threads.get_mut(thread_id).unwrap();
        thread["runs"][0]["status"] = json!("completed");
    }
}

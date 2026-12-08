//! The fake T3's shell snapshot and thread families, for the child-thread
//! cleanup tests: every thread in memory is listed with its `toolOverrides`,
//! and a family answers the thread plus the members a test adds.

use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::{ChatAnswer, ChatFake};

impl ChatFake {
    /// `GET /api/orchestration/shell`: every thread, none archived.
    pub(crate) fn shell(&self) -> Response {
        if self.unreadable.load(Ordering::SeqCst) || self.shell_unreadable.load(Ordering::SeqCst) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        let threads: Vec<Value> = self
            .threads
            .lock()
            .unwrap()
            .values()
            .map(|projection| {
                let thread = &projection["thread"];
                json!({"id": thread["id"], "projectId": "project-fake", "status": "idle",
                       "archivedAt": null, "toolOverrides": thread["toolOverrides"]})
            })
            .collect();
        Json(
            json!({"snapshotSequence": self.next_sequence(), "threads": threads,
                    "archivedThreads": [], "projects": []}),
        )
        .into_response()
    }

    /// `orchestration.getThreadFamily`: the thread and its added members.
    pub(crate) fn family(&self, payload: &Value) -> ChatAnswer {
        let thread_id = payload["threadId"].as_str().unwrap_or_default();
        if !self.threads.lock().unwrap().contains_key(thread_id) {
            return ChatAnswer::Refuse("Thread not found.".into());
        }
        let mut members = vec![json!({"id": thread_id})];
        if let Some(added) = self.families.lock().unwrap().get(thread_id) {
            members.extend(added.iter().map(|id| json!({"id": id})));
        }
        ChatAnswer::Reply(json!({"threads": members}))
    }

    /// A child thread the agent started: a busy first run and the copied
    /// override of `server`, or no override when `server` is `None`.
    pub(crate) fn add_child(&self, child_id: &str, server: Option<&str>) {
        let overrides = server.map_or(Value::Null, |name| json!({"mcpServers": {name: true}}));
        self.threads.lock().unwrap().insert(
            child_id.to_owned(),
            json!({
                "thread": {"id": child_id, "toolOverrides": overrides,
                           "createdAt": "2026-12-07T10:00:00.000Z"},
                "runs": [{"id": format!("run:thread:{child_id}:ordinal:1"), "status": "running",
                          "requestedAt": "2026-12-07T10:00:00.000Z"}],
                "messages": [],
            }),
        );
        self.next_sequence();
    }

    /// Lists `member` in `thread_id`'s family, as a fork or subagent.
    pub(crate) fn add_family_member(&self, thread_id: &str, member: &str) {
        self.families
            .lock()
            .unwrap()
            .entry(thread_id.to_owned())
            .or_default()
            .push(member.to_owned());
    }
}

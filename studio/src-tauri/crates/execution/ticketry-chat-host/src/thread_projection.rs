//! The parts of a thread's snapshot that launch recovery reads: the folder,
//! when it was created, its runs and which messages it holds.
//!
//! Same route as [`crate::thread_snapshot`] (`GET
//! /api/orchestration/threads/<id>`, t3@0.1.14). Run statuses seen in Phase 0
//! are `queued`, `running`, `completed`, `interrupted`, `cancelled` and
//! `failed`; the first two are active.

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;

const PROJECTION_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectedThread {
    #[serde(default)]
    pub(crate) worktree_path: Option<String>,
    #[serde(default)]
    pub(crate) created_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectedRun {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) requested_at: Option<String>,
}

impl ProjectedRun {
    pub(crate) fn is_active(&self) -> bool {
        matches!(self.status.as_str(), "queued" | "running")
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
struct ProjectedMessage {
    id: String,
}

/// One thread as recovery sees it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub(crate) struct ThreadProjection {
    #[serde(default)]
    pub(crate) thread: ProjectedThread,
    #[serde(default)]
    pub(crate) runs: Vec<ProjectedRun>,
    #[serde(default)]
    messages: Vec<ProjectedMessage>,
}

impl ThreadProjection {
    /// Reads a projection from a snapshot answer or a `launchThread` reply,
    /// both of which carry it under `projection`.
    pub(crate) fn from_answer(answer: &Value) -> Option<Self> {
        serde_json::from_value(answer.get("projection")?.clone()).ok()
    }

    pub(crate) fn holds_message(&self, message_id: &str) -> bool {
        self.messages.iter().any(|message| message.id == message_id)
    }

    pub(crate) fn active_runs(&self) -> impl Iterator<Item = &ProjectedRun> {
        self.runs.iter().filter(|run| run.is_active())
    }
}

/// What the host said about a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProjectionRead {
    Present(ThreadProjection),
    Missing,
    /// No answer, or one this build cannot read; nothing may be decided.
    Unreachable,
}

pub(crate) async fn read_projection(
    origin: &str,
    bearer: &BearerToken,
    thread_id: &str,
) -> ProjectionRead {
    let Ok(client) = reqwest::Client::builder()
        .timeout(PROJECTION_TIMEOUT)
        .build()
    else {
        return ProjectionRead::Unreachable;
    };
    let Ok(response) = client
        .get(format!("{origin}/api/orchestration/threads/{thread_id}"))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
    else {
        return ProjectionRead::Unreachable;
    };
    let status = response.status().as_u16();
    let Ok(answer) = response.json::<Value>().await else {
        return ProjectionRead::Unreachable;
    };
    match status {
        200 => ThreadProjection::from_answer(&answer)
            .map_or(ProjectionRead::Unreachable, ProjectionRead::Present),
        404 if answer["reason"] == "thread_not_found" => ProjectionRead::Missing,
        _ => ProjectionRead::Unreachable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = include_str!(
        "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/snapshots/two-th-two.json"
    );

    #[test]
    fn a_recorded_snapshot_reads_its_runs_and_first_message() {
        let answer: Value = serde_json::from_str(TWO).unwrap();
        let projection = ThreadProjection::from_answer(&answer).unwrap();
        assert!(projection.holds_message("msg-th-two"));
        assert!(!projection.holds_message("msg-other"));
        assert_eq!(projection.runs[0].id, "run:thread:th-two:ordinal:1");
        assert_eq!(projection.active_runs().count(), 0);
        assert_eq!(
            projection.thread.created_at.as_deref(),
            Some("2026-12-07T10:45:01.391Z")
        );
    }
}

//! The parts of a thread's snapshot that launch recovery reads: the folder,
//! when it was created, its runs and which messages it holds.
//!
//! Same route as [`crate::thread_snapshot`] (`GET
//! /api/orchestration/threads/<id>`, t3@0.1.14). A run is active until its
//! status is final ([`RunStatus::is_final`]): `preparing`, `starting`,
//! `waiting` and any status this build does not know count as active, so a
//! turn T3 is still bringing up is interrupted, never taken for idle.

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;
use crate::thread_snapshot::RunStatus;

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
    #[serde(default)]
    pub(crate) started_at: Option<String>,
}

impl ProjectedRun {
    pub(crate) fn is_active(&self) -> bool {
        !RunStatus::from(self.status.clone()).is_final()
    }

    /// Requested but never reported running: `queued` or `pending`, with no
    /// start recorded.
    fn never_started(&self) -> bool {
        matches!(self.status.as_str(), "queued" | "pending") && self.started_at.is_none()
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

    /// Leaves out every run that was requested before the sidecar started
    /// and never started. T3 keeps such a run `queued` across a restart (a
    /// SIGKILL leaves it so for good), and no process of the running sidecar
    /// drives it, so an interrupt never settles it. A run that was reported
    /// running or streaming may still have an agent behind it, so it is kept,
    /// interrupted and waited for. So is a run with no readable request time,
    /// and every run when the sidecar's start is unknown.
    pub(crate) fn without_runs_before(
        mut self,
        started: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Self {
        let Some(started) = started else {
            return self;
        };
        self.runs.retain(|run| {
            let requested = run
                .requested_at
                .as_deref()
                .and_then(crate::lifecycle_mapping::stored_time);
            !(run.never_started() && requested.is_some_and(|requested| requested < started))
        });
        self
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

    #[test]
    fn a_run_is_active_until_its_status_is_final() {
        let run = |status: &str| ProjectedRun {
            id: "run-1".into(),
            status: status.into(),
            requested_at: None,
            started_at: None,
        };
        for status in [
            "preparing",
            "queued",
            "starting",
            "running",
            "waiting",
            "",
            "new",
        ] {
            assert!(run(status).is_active(), "{status}");
        }
        for status in [
            "completed",
            "interrupted",
            "cancelled",
            "rolled_back",
            "failed",
        ] {
            assert!(!run(status).is_active(), "{status}");
        }
    }
}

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
    #[serde(default)]
    pub(crate) queue_held: Option<bool>,
}

impl ProjectedRun {
    pub(crate) fn is_active(&self) -> bool {
        !RunStatus::from(self.status.clone()).is_final()
    }

    /// Queued, held and never started. T3's restart recovery puts a run it
    /// found in flight back as `queued` with `queueHeld: true`, and only a
    /// person's send releases a held run; an unheld queued run is started by
    /// the live sidecar once the run before it ends.
    fn held_and_never_started(&self) -> bool {
        self.status == "queued" && self.queue_held == Some(true) && self.started_at.is_none()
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

    /// Leaves out every held queued run that never started: no process
    /// drives it and an interrupt never settles it (a SIGKILLed sidecar's
    /// in-flight run comes back so). A run that was reported running, or an
    /// unheld queued run the sidecar may still start, is kept, interrupted
    /// and waited for. No wall clock decides it.
    pub(crate) fn without_held_unstarted_runs(mut self) -> Self {
        self.runs.retain(|run| !run.held_and_never_started());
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
    match read_projection_value(origin, bearer, thread_id).await {
        RawProjection::Present(projection) => serde_json::from_value(projection)
            .map_or(ProjectionRead::Unreachable, ProjectionRead::Present),
        RawProjection::Missing => ProjectionRead::Missing,
        RawProjection::Unreachable => ProjectionRead::Unreachable,
    }
}

/// A thread's whole projection, undecoded, for readers that need fields
/// [`ThreadProjection`] leaves out (delegation's subagents and lineage).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RawProjection {
    Present(Value),
    Missing,
    Unreachable,
}

pub(crate) async fn read_projection_value(
    origin: &str,
    bearer: &BearerToken,
    thread_id: &str,
) -> RawProjection {
    let Ok(client) = reqwest::Client::builder()
        .timeout(PROJECTION_TIMEOUT)
        .build()
    else {
        return RawProjection::Unreachable;
    };
    let Ok(response) = client
        .get(crate::thread_route::thread_route(origin, thread_id))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
    else {
        return RawProjection::Unreachable;
    };
    let status = response.status().as_u16();
    let Ok(answer) = response.json::<Value>().await else {
        return RawProjection::Unreachable;
    };
    match status {
        200 => match answer.get("projection") {
            Some(projection) if projection.is_object() => RawProjection::Present(projection.clone()),
            _ => RawProjection::Unreachable,
        },
        404 if answer["reason"] == "thread_not_found" => RawProjection::Missing,
        _ => RawProjection::Unreachable,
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
            queue_held: None,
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

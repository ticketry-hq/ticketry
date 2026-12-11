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

use crate::attached_auth_http::{loopback_client, read_json, AuthCallError};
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
    let Ok(client) = reqwest::Client::builder()
        .timeout(PROJECTION_TIMEOUT)
        .build()
    else {
        return ProjectionRead::Unreachable;
    };
    let Ok(url) = reqwest::Url::parse(&format!("{origin}/api/orchestration/threads/{thread_id}"))
    else {
        return ProjectionRead::Unreachable;
    };
    let Ok(response) = projection_request(&client, url, bearer).send().await else {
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

/// The only projection fields needed to associate an existing checkout.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectedWorktreeChat {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) worktree_path: Option<String>,
}

/// Called after the attached loopback descriptor has been verified.
pub(crate) async fn read_local_worktree_projection(
    port: u16,
    bearer: &BearerToken,
    thread_id: &str,
) -> Result<ProjectedWorktreeChat, AuthCallError> {
    #[derive(Deserialize)]
    struct Answer {
        projection: Projection,
    }

    #[derive(Deserialize)]
    struct Projection {
        thread: ProjectedWorktreeChat,
    }

    let client = loopback_client(PROJECTION_TIMEOUT).map_err(|_| AuthCallError::Transport)?;
    let mut url = reqwest::Url::parse(&format!("http://127.0.0.1:{port}"))
        .map_err(|_| AuthCallError::Transport)?;
    url.path_segments_mut()
        .map_err(|_| AuthCallError::Transport)?
        .extend(["api", "orchestration", "threads", thread_id]);
    let response = projection_request(&client, url, bearer)
        .send()
        .await
        .map_err(|_| AuthCallError::Transport)?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return match response.json::<Value>().await {
            Ok(body) if body["reason"] == "thread_not_found" => {
                Err(AuthCallError::Refused { status: 404 })
            }
            _ => Err(AuthCallError::Unreadable),
        };
    }
    let answer: Answer = read_json(Ok(response)).await?;
    Ok(answer.projection.thread)
}

fn projection_request(
    client: &reqwest::Client,
    url: reqwest::Url,
    bearer: &BearerToken,
) -> reqwest::RequestBuilder {
    client
        .get(url)
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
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

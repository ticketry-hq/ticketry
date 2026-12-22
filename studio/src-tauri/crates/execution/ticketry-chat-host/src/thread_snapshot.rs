//! A thread's standing, runs and runtime requests on the chat host, read
//! from T3's snapshot route.
//!
//! `GET /api/orchestration/threads/<id>` with the bearer and
//! `x-t3-orchestration-protocol: 2` answers
//! `{snapshotSequence, projection: {thread: {archivedAt, deletedAt, …}, …}}`, or
//! 404 `{"code": "not_found", "reason": "thread_not_found"}` (Phase 0, t3@0.1.14).

use std::time::Duration;

use serde::Deserialize;

use crate::chat_endpoint::ChatEndpoint;
use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;

const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(3);

/// What the host says about one thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadStanding {
    Present,
    Archived,
    Deleted,
    Missing,
    /// No answer, or an answer this build cannot read.
    Unreachable,
}

/// One snapshot as the watcher reads it. Unknown fields are ignored and
/// statuses are open, so a newer T3 adds values without breaking the read.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ThreadSnapshot {
    #[serde(rename = "snapshotSequence", default)]
    pub(crate) sequence: i64,
    pub(crate) projection: SnapshotProjection,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotProjection {
    pub(crate) thread: SnapshotThread,
    #[serde(default)]
    pub(crate) runs: Vec<SnapshotRun>,
    #[serde(default)]
    pub(crate) runtime_requests: Vec<RuntimeRequest>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotThread {
    #[serde(default)]
    archived_at: Option<serde_json::Value>,
    #[serde(default)]
    deleted_at: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) settled_override: Option<String>,
    #[serde(default)]
    pub(crate) settled_at: Option<String>,
    #[serde(default)]
    pub(crate) unsettled_at: Option<String>,
}

/// How the host closed a thread, with T3's own time when it gave one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ThreadClosure {
    Open,
    Archived(Option<String>),
    Deleted(Option<String>),
}

impl SnapshotThread {
    pub(crate) fn is_settled(&self) -> bool {
        self.settled_override.as_deref() == Some("settled")
    }

    pub(crate) fn closure(&self) -> ThreadClosure {
        let set = |value: &Option<serde_json::Value>| match value {
            None | Some(serde_json::Value::Null) => None,
            Some(value) => Some(value.as_str().map(str::to_owned)),
        };
        if let Some(at) = set(&self.deleted_at) {
            ThreadClosure::Deleted(at)
        } else if let Some(at) = set(&self.archived_at) {
            ThreadClosure::Archived(at)
        } else {
            ThreadClosure::Open
        }
    }
}

/// `runs[]`: one turn of the thread.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotRun {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) ordinal: i64,
    #[serde(default)]
    pub(crate) status: RunStatus,
    #[serde(default)]
    pub(crate) requested_at: Option<String>,
    #[serde(default)]
    pub(crate) started_at: Option<String>,
    #[serde(default)]
    pub(crate) completed_at: Option<String>,
    /// The message that asked for this turn.
    #[serde(default)]
    pub(crate) user_message_id: Option<String>,
    #[serde(default)]
    pub(crate) restart_continuation: Option<serde_json::Value>,
}

/// A run status; values this build does not know are kept as text.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(from = "String")]
pub(crate) enum RunStatus {
    Preparing,
    Queued,
    Starting,
    Running,
    Waiting,
    Completed,
    Interrupted,
    Cancelled,
    RolledBack,
    Failed,
    #[default]
    Unknown,
    Other(String),
}

impl From<String> for RunStatus {
    fn from(value: String) -> Self {
        match value.as_str() {
            "preparing" => Self::Preparing,
            "queued" => Self::Queued,
            "starting" => Self::Starting,
            "running" => Self::Running,
            "waiting" => Self::Waiting,
            "completed" => Self::Completed,
            "interrupted" => Self::Interrupted,
            "cancelled" | "canceled" => Self::Cancelled,
            "rolled_back" | "rolled-back" | "rolledBack" => Self::RolledBack,
            "failed" => Self::Failed,
            _ => Self::Other(value),
        }
    }
}

impl RunStatus {
    /// A status T3 never moves a run out of.
    pub(crate) fn is_final(&self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Interrupted | Self::Cancelled | Self::RolledBack | Self::Failed
        )
    }
}

/// `runtimeRequests[]`: an approval or question that blocks a turn.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeRequest {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) status: RequestStatus,
    #[serde(default)]
    pub(crate) response_capability: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) created_at: Option<String>,
    #[serde(default)]
    pub(crate) resolved_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(from = "String")]
pub(crate) enum RequestStatus {
    #[default]
    Pending,
    Resolved,
    Cancelled,
    Other(String),
}

impl From<String> for RequestStatus {
    fn from(value: String) -> Self {
        match value.as_str() {
            "pending" => Self::Pending,
            "resolved" => Self::Resolved,
            "cancelled" | "canceled" => Self::Cancelled,
            _ => Self::Other(value),
        }
    }
}

/// What one snapshot read found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SnapshotRead {
    Present(ThreadSnapshot),
    Missing,
    /// No answer, or one this build cannot read; nothing may be decided.
    Unreachable,
}

#[derive(Deserialize)]
struct NotFound {
    #[serde(default)]
    reason: String,
}

/// Reads one thread's standing from `endpoint`.
pub async fn fetch_thread_standing<E: ChatEndpoint + ?Sized>(
    endpoint: &E,
    thread_id: &str,
) -> ThreadStanding {
    endpoint.thread_standing(thread_id).await
}

/// One snapshot read with `bearer`.
pub(crate) async fn standing_with_bearer(
    origin: &str,
    bearer: &str,
    thread_id: &str,
) -> ThreadStanding {
    let Ok(client) = reqwest::Client::builder().timeout(SNAPSHOT_TIMEOUT).build() else {
        return ThreadStanding::Unreachable;
    };
    let url = crate::thread_route::thread_route(origin, thread_id);
    let Ok(response) = client
        .get(url)
        .bearer_auth(bearer)
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
    else {
        return ThreadStanding::Unreachable;
    };
    let status = response.status().as_u16();
    match response.bytes().await {
        Ok(body) => standing_from_answer(status, &body),
        Err(_) => ThreadStanding::Unreachable,
    }
}

/// The whole snapshot of `thread_id`, read with `bearer`.
pub(crate) async fn fetch_snapshot(
    origin: &str,
    bearer: &BearerToken,
    thread_id: &str,
) -> SnapshotRead {
    let Ok(client) = reqwest::Client::builder().timeout(SNAPSHOT_TIMEOUT).build() else {
        return SnapshotRead::Unreachable;
    };
    let Ok(response) = client
        .get(crate::thread_route::thread_route(origin, thread_id))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
    else {
        return SnapshotRead::Unreachable;
    };
    let status = response.status().as_u16();
    match response.bytes().await {
        Ok(body) => snapshot_from_answer(status, &body),
        Err(_) => SnapshotRead::Unreachable,
    }
}

/// Maps one HTTP answer to a snapshot read.
pub(crate) fn snapshot_from_answer(status: u16, body: &[u8]) -> SnapshotRead {
    match status {
        200 => serde_json::from_slice::<ThreadSnapshot>(body)
            .map_or(SnapshotRead::Unreachable, SnapshotRead::Present),
        404 => match serde_json::from_slice::<NotFound>(body) {
            Ok(answer) if answer.reason == "thread_not_found" => SnapshotRead::Missing,
            _ => SnapshotRead::Unreachable,
        },
        _ => SnapshotRead::Unreachable,
    }
}

/// Maps one HTTP answer to a standing.
fn standing_from_answer(status: u16, body: &[u8]) -> ThreadStanding {
    match snapshot_from_answer(status, body) {
        SnapshotRead::Present(snapshot) => match snapshot.projection.thread.closure() {
            ThreadClosure::Open => ThreadStanding::Present,
            ThreadClosure::Archived(_) => ThreadStanding::Archived,
            ThreadClosure::Deleted(_) => ThreadStanding::Deleted,
        },
        SnapshotRead::Missing => ThreadStanding::Missing,
        SnapshotRead::Unreachable => ThreadStanding::Unreachable,
    }
}

#[cfg(test)]
#[path = "thread_snapshot_tests.rs"]
mod tests;

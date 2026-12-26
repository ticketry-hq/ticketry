//! A thread's standing, runs and runtime requests on the chat host, as T3's
//! snapshot routes (`snapshot_request`) answer them.
//!
//! The answer is `{snapshotSequence, projection: {thread: {archivedAt, deletedAt, …}, …}}`, or
//! 404 `{"code": "not_found", "reason": "thread_not_found"}` (Phase 0, t3@0.1.14).

use serde::Deserialize;

use crate::chat_endpoint::ChatEndpoint;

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
    /// Set on a bounded snapshot that leaves out older history.
    #[serde(default)]
    pub(crate) has_more_history: bool,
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
    pub(crate) title: Option<String>,
    /// Set while T3 is making a title.
    #[serde(default)]
    pub(crate) title_regeneration: Option<serde_json::Value>,
    #[serde(default)]
    archived_at: Option<serde_json::Value>,
    #[serde(default)]
    deleted_at: Option<serde_json::Value>,
}

/// How the host closed a thread, with T3's own time when it gave one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ThreadClosure {
    Open,
    Archived(Option<String>),
    Deleted(Option<String>),
}

impl SnapshotThread {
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

impl RuntimeRequest {
    /// The agent wants to do something and needs a yes or no. Everything else
    /// (a question, or a kind this build does not know) waits for input.
    pub(crate) fn asks_permission(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "command" | "file-change" | "file-read" | "permission" | "mcp-elicitation"
        )
    }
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

/// Maps one HTTP answer to a snapshot read.
pub(crate) fn snapshot_from_answer(status: u16, body: &[u8]) -> SnapshotRead {
    match status {
        200 => serde_json::from_slice::<ThreadSnapshot>(body)
            .map_or(SnapshotRead::Unreachable, SnapshotRead::Present),
        404 if says_thread_not_found(body) => SnapshotRead::Missing,
        _ => SnapshotRead::Unreachable,
    }
}

/// Whether a 404 body names the thread as missing, rather than the route.
pub(crate) fn says_thread_not_found(body: &[u8]) -> bool {
    serde_json::from_slice::<NotFound>(body).is_ok_and(|answer| answer.reason == "thread_not_found")
}

/// The standing a snapshot read shows.
pub(crate) fn standing_of(read: SnapshotRead) -> ThreadStanding {
    match read {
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

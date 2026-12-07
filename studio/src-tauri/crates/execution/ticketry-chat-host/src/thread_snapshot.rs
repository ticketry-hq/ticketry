//! A thread's standing on the chat host, read from T3's snapshot route.
//!
//! `GET /api/orchestration/threads/<id>` with the bearer and
//! `x-t3-orchestration-protocol: 2` answers
//! `{snapshotSequence, projection: {thread: {archivedAt, deletedAt, …}, …}}`, or
//! 404 `{"code": "not_found", "reason": "thread_not_found"}` (Phase 0, t3@0.1.14).

use std::time::Duration;

use serde::Deserialize;

use crate::chat_endpoint::ChatEndpoint;
use crate::pin::{PROTOCOL_HEADER, T3_PIN};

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

#[derive(Deserialize)]
struct Snapshot {
    projection: Projection,
}

#[derive(Deserialize)]
struct Projection {
    thread: ThreadFields,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadFields {
    #[serde(default)]
    archived_at: Option<serde_json::Value>,
    #[serde(default)]
    deleted_at: Option<serde_json::Value>,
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
    let url = format!("{origin}/api/orchestration/threads/{thread_id}");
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

/// Maps one HTTP answer to a standing.
fn standing_from_answer(status: u16, body: &[u8]) -> ThreadStanding {
    match status {
        200 => match serde_json::from_slice::<Snapshot>(body) {
            Ok(snapshot) => {
                let set = |value: &Option<serde_json::Value>| {
                    value.as_ref().is_some_and(|v| !v.is_null())
                };
                let thread = &snapshot.projection.thread;
                if set(&thread.deleted_at) {
                    ThreadStanding::Deleted
                } else if set(&thread.archived_at) {
                    ThreadStanding::Archived
                } else {
                    ThreadStanding::Present
                }
            }
            Err(_) => ThreadStanding::Unreachable,
        },
        404 => match serde_json::from_slice::<NotFound>(body) {
            Ok(answer) if answer.reason == "thread_not_found" => ThreadStanding::Missing,
            _ => ThreadStanding::Unreachable,
        },
        _ => ThreadStanding::Unreachable,
    }
}

#[cfg(test)]
#[path = "thread_snapshot_tests.rs"]
mod tests;

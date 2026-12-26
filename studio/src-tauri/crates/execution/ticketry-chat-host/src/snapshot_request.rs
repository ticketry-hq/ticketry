//! Reads one thread from T3 without its whole history.
//!
//! `GET /api/orchestration/threads/<id>` answers with every message and tool
//! result the thread ever had: tens of megabytes for a long chat, which T3
//! encodes and this process holds only to read a few statuses. The `/bounded`
//! route answers in the same shape with every run, every open request and the
//! recent history only, so it is asked first. The whole snapshot is read when
//! the bounded one cannot stand in for it:
//!
//! - T3 does not know the route (a release before it);
//! - the watcher is behind by several runs and older history was left out: a
//!   request answered in one of them may be missing.

use std::sync::LazyLock;
use std::time::Duration;

use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;
use crate::thread_snapshot::{
    snapshot_from_answer, standing_of, SnapshotRead, ThreadSnapshot, ThreadStanding,
};

const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(3);
/// Tool results are left out and no item is sent twice.
const BOUNDED: &str = "/bounded?deferWork=1&compactTurnItems=1&dedupeBodies=1";

/// One client for every read: the watcher makes several each second. No
/// connection is kept, because an open one counts as use of a sidecar that
/// may rest.
static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .pool_max_idle_per_host(0)
        .build()
        .ok()
});

/// One thread's standing, read with `bearer`.
pub(crate) async fn standing_with_bearer(
    origin: &str,
    bearer: &str,
    thread_id: &str,
) -> ThreadStanding {
    standing_of(read(origin, bearer, thread_id, |_| true).await)
}

/// The runs and requests of `thread_id` from the run `from_ordinal` on.
pub(crate) async fn fetch_snapshot(
    origin: &str,
    bearer: &BearerToken,
    thread_id: &str,
    from_ordinal: i64,
) -> SnapshotRead {
    read(origin, bearer.expose_for_header(), thread_id, |snapshot| {
        holds_every_request_from(snapshot, from_ordinal)
    })
    .await
}

fn holds_every_request_from(snapshot: &ThreadSnapshot, ordinal: i64) -> bool {
    let runs = &snapshot.projection.runs;
    !snapshot.has_more_history || runs.iter().filter(|run| run.ordinal >= ordinal).count() <= 1
}

async fn read(
    origin: &str,
    bearer: &str,
    thread_id: &str,
    enough: impl FnOnce(&ThreadSnapshot) -> bool,
) -> SnapshotRead {
    let whole = format!("{origin}/api/orchestration/threads/{thread_id}");
    let Some((status, body)) = answer(&format!("{whole}{BOUNDED}"), bearer).await else {
        return SnapshotRead::Unreachable;
    };
    match snapshot_from_answer(status, body.as_ref()) {
        SnapshotRead::Present(snapshot) if enough(&snapshot) => {
            return SnapshotRead::Present(snapshot)
        }
        SnapshotRead::Missing => return SnapshotRead::Missing,
        SnapshotRead::Unreachable if !matches!(status, 200 | 404) => {
            return SnapshotRead::Unreachable
        }
        SnapshotRead::Present(_) | SnapshotRead::Unreachable => {}
    }
    drop(body);
    match answer(&whole, bearer).await {
        Some((status, body)) => snapshot_from_answer(status, body.as_ref()),
        None => SnapshotRead::Unreachable,
    }
}

/// The status and body of the whole snapshot, every message included, for a
/// person reading the chat. `None` when no whole answer came within `timeout`.
pub(crate) async fn whole_snapshot(
    origin: &str,
    bearer: &str,
    thread_id: &str,
    timeout: Duration,
) -> Option<(u16, impl AsRef<[u8]>)> {
    let url = format!("{origin}/api/orchestration/threads/{thread_id}");
    answer_within(&url, bearer, timeout).await
}

async fn answer(url: &str, bearer: &str) -> Option<(u16, impl AsRef<[u8]>)> {
    answer_within(url, bearer, SNAPSHOT_TIMEOUT).await
}

async fn answer_within(
    url: &str,
    bearer: &str,
    timeout: Duration,
) -> Option<(u16, impl AsRef<[u8]>)> {
    let response = CLIENT
        .as_ref()?
        .get(url)
        .timeout(timeout)
        .bearer_auth(bearer)
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
        .ok()?;
    let status = response.status().as_u16();
    Some((status, response.bytes().await.ok()?))
}

#[cfg(test)]
#[path = "snapshot_request_tests.rs"]
mod tests;

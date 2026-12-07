//! From a stored watch cursor and one thread snapshot to the ordered
//! lifecycle facts of a chat run, stamped only with T3's own times.
//!
//! Every run at or past the stored ordinal is mapped again on each new
//! snapshot, so the current run finishing is seen even though its ordinal did
//! not move; the ordinal only advances past runs with a final status.
//! Re-mapping is harmless: each fact carries the same T3 time every time, and
//! the lifecycle store drops a fact older than, or equal to, what it holds.
//!
//! | T3 says                                  | fact            |
//! |------------------------------------------|-----------------|
//! | preparing, queued, starting              | (session_start) then turn_start |
//! | running                                  | turn_start      |
//! | a request opened                         | awaiting_input  |
//! | a request resolved (approved, answered)  | turn_start      |
//! | a request cancelled (a lost approval)    | turn_complete   |
//! | waiting                                  | awaiting_input  |
//! | completed, interrupted, cancelled, rolled_back | turn_complete |
//! | failed                                   | error           |
//!
//! Pure: never reads the clock and never ends a run (`run_end` does that).

use chrono::{DateTime, Utc};

use crate::thread_snapshot::{RequestStatus, RunStatus, SnapshotRun, ThreadSnapshot};

/// Where the watcher stands on one thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WatchCursor {
    /// The first run not yet known to be final.
    pub(crate) ordinal: i64,
    /// The last snapshot sequence mapped.
    pub(crate) sequence: Option<i64>,
    /// The run already holds a lifecycle state (the launch settlement wrote
    /// one), so no `session_start` is owed. Not stored.
    pub(crate) started: bool,
}

/// One lifecycle fact for the run, at a T3 time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MappedFact {
    pub(crate) kind: &'static str,
    pub(crate) at: String,
}

/// The lifecycle state a fact kind lands in (mirrors the Runs reducer for
/// the kinds this module emits).
pub(crate) fn state_of(kind: &str) -> &'static str {
    match kind {
        "session_start" => "starting",
        "turn_start" => "working",
        "awaiting_input" => "needs_input",
        "turn_complete" => "turn_complete",
        "error" => "error",
        _ => "unknown",
    }
}

/// The facts `snapshot` adds past `cursor`, in order, and the next cursor.
pub(crate) fn map_snapshot(
    cursor: &WatchCursor,
    snapshot: &ThreadSnapshot,
) -> (Vec<MappedFact>, WatchCursor) {
    if cursor.sequence == Some(snapshot.sequence) {
        return (Vec::new(), *cursor);
    }
    let mut runs: Vec<&SnapshotRun> = snapshot
        .projection
        .runs
        .iter()
        .filter(|run| run.ordinal >= cursor.ordinal)
        .collect();
    runs.sort_by_key(|run| run.ordinal);

    let mut facts = Vec::new();
    let mut started = cursor.started;
    let mut earlier_active = false;
    for run in &runs {
        // A turn queued behind an active one has not begun.
        if !(earlier_active && is_waiting_to_begin(&run.status)) {
            map_run(run, snapshot, &mut started, &mut facts);
        }
        earlier_active |= !run.status.is_final();
    }
    let mut stamped: Vec<(DateTime<Utc>, MappedFact)> = facts
        .into_iter()
        .filter_map(|fact| Some((parse(&fact.at)?, fact)))
        .collect();
    stamped.sort_by_key(|(at, _)| *at);
    let mut ordered: Vec<MappedFact> = Vec::with_capacity(stamped.len());
    for (_, fact) in stamped {
        if ordered
            .last()
            .is_none_or(|last| state_of(last.kind) != state_of(fact.kind))
        {
            ordered.push(fact);
        }
    }

    let ordinal = runs
        .iter()
        .find(|run| !run.status.is_final())
        .map(|run| run.ordinal)
        .or_else(|| runs.last().map(|run| run.ordinal + 1))
        .unwrap_or(cursor.ordinal);
    let next = WatchCursor {
        ordinal,
        sequence: Some(snapshot.sequence),
        started,
    };
    (ordered, next)
}

fn is_waiting_to_begin(status: &RunStatus) -> bool {
    matches!(
        status,
        RunStatus::Preparing | RunStatus::Queued | RunStatus::Starting
    )
}

fn map_run(
    run: &SnapshotRun,
    snapshot: &ThreadSnapshot,
    started: &mut bool,
    facts: &mut Vec<MappedFact>,
) {
    let push = |facts: &mut Vec<MappedFact>, kind, at: &Option<String>| {
        if let Some(at) = at {
            facts.push(MappedFact {
                kind,
                at: at.clone(),
            });
        }
    };
    if !*started && run.requested_at.is_some() {
        push(facts, "session_start", &run.requested_at);
        *started = true;
    }
    let begun = if is_waiting_to_begin(&run.status) {
        run.requested_at.clone()
    } else {
        run.started_at.clone().or_else(|| run.requested_at.clone())
    };
    push(facts, "turn_start", &begun);

    let mut latest = begun.clone();
    for request in requests_of(run, snapshot) {
        push(facts, "awaiting_input", &request.created_at);
        match request.status {
            RequestStatus::Resolved => push(facts, "turn_start", &request.resolved_at),
            RequestStatus::Cancelled => push(facts, "turn_complete", &request.resolved_at),
            RequestStatus::Pending | RequestStatus::Other(_) => {}
        }
        for at in [&request.created_at, &request.resolved_at] {
            if later(at, &latest) {
                latest = at.clone();
            }
        }
    }

    let ended = run.completed_at.clone().or(latest.clone());
    match run.status {
        RunStatus::Completed
        | RunStatus::Interrupted
        | RunStatus::Cancelled
        | RunStatus::RolledBack => push(facts, "turn_complete", &ended),
        RunStatus::Failed => push(facts, "error", &ended),
        RunStatus::Waiting => push(facts, "awaiting_input", &latest),
        RunStatus::Preparing
        | RunStatus::Queued
        | RunStatus::Starting
        | RunStatus::Running
        | RunStatus::Unknown
        | RunStatus::Other(_) => {}
    }
}

/// The requests opened while `run` was the thread's turn. Turns in one
/// thread do not overlap, so the turn's span decides.
fn requests_of<'a>(
    run: &SnapshotRun,
    snapshot: &'a ThreadSnapshot,
) -> impl Iterator<Item = &'a crate::thread_snapshot::RuntimeRequest> {
    let from = run
        .started_at
        .as_deref()
        .or(run.requested_at.as_deref())
        .and_then(parse);
    let until = run.completed_at.as_deref().and_then(parse);
    snapshot
        .projection
        .runtime_requests
        .iter()
        .filter(move |request| {
            let Some(at) = request.created_at.as_deref().and_then(parse) else {
                return false;
            };
            from.is_some_and(|from| at >= from) && until.is_none_or(|until| at <= until)
        })
}

fn later(candidate: &Option<String>, than: &Option<String>) -> bool {
    match (
        candidate.as_deref().and_then(parse),
        than.as_deref().and_then(parse),
    ) {
        (Some(candidate), Some(than)) => candidate > than,
        (Some(_), None) => true,
        _ => false,
    }
}

/// T3 stamps every time as RFC 3339 UTC (`2026-12-07T10:44:13.836Z`).
pub(crate) fn parse(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

/// A stored Ticketry time: RFC 3339, or SQLite's `datetime` shape.
pub(crate) fn stored_time(text: &str) -> Option<DateTime<Utc>> {
    parse(text).or_else(|| {
        chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f")
            .ok()
            .map(|time| time.and_utc())
    })
}

#[cfg(test)]
#[path = "lifecycle_mapping_tests.rs"]
mod tests;

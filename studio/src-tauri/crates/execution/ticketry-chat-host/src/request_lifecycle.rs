//! What a turn waits for while its requests open and close.
//!
//! One turn can hold several requests at once (an agent that runs two tools
//! together asks for both), so a fact is about all of them: the turn waits
//! for its oldest open request, and goes on only when the last one closes.

use chrono::{DateTime, Utc};

use crate::lifecycle_mapping::{parse, MappedFact};
use crate::thread_snapshot::{RequestStatus, RuntimeRequest};

/// The fact kind of a turn that waits for `request`.
pub(crate) fn waits_for(request: &RuntimeRequest) -> &'static str {
    if request.asks_permission() {
        "permission_required"
    } else {
        "awaiting_input"
    }
}

/// The oldest request still open in the snapshot.
pub(crate) fn oldest_open<'a>(requests: &[&'a RuntimeRequest]) -> Option<&'a RuntimeRequest> {
    oldest(requests, |request| closed_at(request).is_none())
}

/// The turn's request facts in time order. Requests that open or close at one
/// instant give one fact, since the lifecycle store keeps only the first of
/// two facts with the same time.
pub(crate) fn request_facts(requests: &[&RuntimeRequest]) -> Vec<MappedFact> {
    let mut moments: Vec<(DateTime<Utc>, &str)> = requests
        .iter()
        .flat_map(|request| [request.created_at.as_deref(), closed_at(request)])
        .flatten()
        .filter_map(|text| Some((parse(text)?, text)))
        .collect();
    moments.sort_by_key(|(at, _)| *at);
    moments.dedup_by_key(|(at, _)| *at);
    moments
        .into_iter()
        .map(|(now, text)| MappedFact {
            kind: standing_at(requests, now),
            at: text.to_owned(),
        })
        .collect()
}

fn standing_at(requests: &[&RuntimeRequest], now: DateTime<Utc>) -> &'static str {
    let closed = |request: &RuntimeRequest| closed_at(request).and_then(parse);
    let open = oldest(requests, |request| {
        opened(request).is_some_and(|at| at <= now) && closed(request).is_none_or(|at| at > now)
    });
    if let Some(request) = open {
        return waits_for(request);
    }
    let resolved_now = requests
        .iter()
        .any(|request| request.status == RequestStatus::Resolved && closed(request) == Some(now));
    if resolved_now {
        "turn_start"
    } else {
        "turn_complete"
    }
}

fn oldest<'a>(
    requests: &[&'a RuntimeRequest],
    matches: impl Fn(&RuntimeRequest) -> bool,
) -> Option<&'a RuntimeRequest> {
    requests
        .iter()
        .copied()
        .filter(|request| matches(request))
        .min_by_key(|request| opened(request))
}

fn opened(request: &RuntimeRequest) -> Option<DateTime<Utc>> {
    request.created_at.as_deref().and_then(parse)
}

/// When T3 closed the request. Any status but pending counts (T3 also has
/// `expired`), as long as T3 says when.
fn closed_at(request: &RuntimeRequest) -> Option<&str> {
    request
        .resolved_at
        .as_deref()
        .filter(|_| request.status != RequestStatus::Pending)
}

#[cfg(test)]
#[path = "request_lifecycle_tests.rs"]
mod tests;

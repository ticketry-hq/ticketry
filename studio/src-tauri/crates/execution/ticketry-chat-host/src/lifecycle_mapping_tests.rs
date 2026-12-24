use serde_json::{json, Value};

use super::*;
use crate::thread_snapshot::{snapshot_from_answer, SnapshotRead};

const SNAPSHOTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/snapshots"
);

fn snapshot(value: Value) -> ThreadSnapshot {
    match snapshot_from_answer(200, value.to_string().as_bytes()) {
        SnapshotRead::Present(snapshot) => snapshot,
        other => panic!("not a snapshot: {other:?}"),
    }
}

fn recorded(name: &str) -> ThreadSnapshot {
    let body = std::fs::read(format!("{SNAPSHOTS}/{name}")).unwrap();
    match snapshot_from_answer(200, &body) {
        SnapshotRead::Present(snapshot) => snapshot,
        other => panic!("{name}: {other:?}"),
    }
}

fn run(ordinal: i64, status: &str, minute: u32, done: bool) -> Value {
    json!({
        "id": format!("run:{ordinal}"), "ordinal": ordinal, "status": status,
        "requestedAt": format!("2026-12-07T10:{minute:02}:00.000Z"),
        "startedAt": format!("2026-12-07T10:{minute:02}:01.000Z"),
        "completedAt": if done { json!(format!("2026-12-07T10:{minute:02}:30.000Z")) } else { Value::Null },
    })
}

fn thread(sequence: i64, runs: Vec<Value>, requests: Vec<Value>) -> ThreadSnapshot {
    snapshot(json!({
        "snapshotSequence": sequence,
        "projection": {"thread": {"id": "t", "archivedAt": null, "deletedAt": null},
                       "runs": runs, "runtimeRequests": requests, "messages": []},
    }))
}

fn live() -> WatchCursor {
    WatchCursor {
        ordinal: 0,
        sequence: None,
        started: true,
    }
}

fn kinds(facts: &[MappedFact]) -> Vec<&'static str> {
    facts.iter().map(|fact| fact.kind).collect()
}

#[test]
fn every_run_status_maps_to_its_fact() {
    let cases = [
        ("preparing", false, vec!["turn_start"]),
        ("queued", false, vec!["turn_start"]),
        ("starting", false, vec!["turn_start"]),
        ("running", false, vec!["turn_start"]),
        ("waiting", false, vec!["turn_start", "awaiting_input"]),
        ("completed", true, vec!["turn_start", "turn_complete"]),
        ("interrupted", true, vec!["turn_start", "turn_complete"]),
        ("cancelled", true, vec!["turn_start", "turn_complete"]),
        ("rolled_back", true, vec!["turn_start", "turn_complete"]),
        ("failed", true, vec!["turn_start", "error"]),
        ("something_new", false, vec!["turn_start"]),
    ];
    for (status, done, expected) in cases {
        let (facts, _) = map_snapshot(&live(), &thread(2, vec![run(1, status, 0, done)], vec![]));
        assert_eq!(kinds(&facts), expected, "{status}");
    }
}

#[test]
fn a_run_not_yet_started_owes_a_session_start_first() {
    let cursor = WatchCursor {
        started: false,
        ..live()
    };
    let (facts, next) = map_snapshot(
        &cursor,
        &thread(2, vec![run(1, "queued", 0, false)], vec![]),
    );
    assert_eq!(kinds(&facts), ["session_start", "turn_start"]);
    assert!(next.started);
}

#[test]
fn every_phase_zero_snapshot_lands_in_the_state_t3_shows() {
    let cases = [
        ("approval-before-th-appro.json", "permission_required"),
        ("approval-after-th-appro.json", "turn_complete"),
        ("codex-approval-before.json", "permission_required"),
        ("codex-approval-after.json", "turn_complete"),
        ("codex-question-before.json", "needs_input"),
        ("codex-question-after.json", "turn_complete"),
        ("question-th-quest.json", "needs_input"),
        ("codex-failed.json", "error"),
        ("codex-interrupted.json", "turn_complete"),
        ("codex-stop-pending.json", "permission_required"),
        ("codex-stop-after-restart.json", "turn_complete"),
        ("kill-th-kill.json", "working"),
        ("g2-a.json", "working"),
        ("two-th-two.json", "turn_complete"),
        ("pwd-f-run-cx.json", "turn_complete"),
        ("stop2-th-int2.json", "turn_complete"),
    ];
    for (name, state) in cases {
        let (facts, _) = map_snapshot(&live(), &recorded(name));
        assert_eq!(state_of(facts.last().unwrap().kind), state, "{name}");
    }
}

#[test]
fn a_lost_approval_maps_to_turn_complete_at_t3s_times() {
    let snapshot = recorded("approval-after-th-appro.json");
    let (facts, next) = map_snapshot(&live(), &snapshot);
    assert_eq!(
        kinds(&facts),
        ["turn_start", "permission_required", "turn_complete"]
    );
    assert_eq!(facts[1].at, "2026-12-07T10:44:17.384Z");
    assert_eq!(
        facts[2].at, "2026-12-07T10:44:30.759Z",
        "the request's resolvedAt"
    );
    assert_eq!(next.ordinal, 2);
}

#[test]
fn an_approval_then_resume_starts_the_turn_again_at_resolved_at() {
    let (before, cursor) = map_snapshot(&live(), &recorded("codex-approval-before.json"));
    assert_eq!(kinds(&before), ["turn_start", "permission_required"]);
    assert_eq!(cursor.ordinal, 1, "a running turn keeps the ordinal");
    let after = recorded("codex-approval-after.json");
    let (facts, _) = map_snapshot(&cursor, &after);
    assert_eq!(
        kinds(&facts),
        [
            "turn_start",
            "permission_required",
            "turn_start",
            "turn_complete"
        ]
    );
    let resolved = after.projection.runtime_requests[0].resolved_at.clone();
    assert_eq!(Some(facts[2].at.clone()), resolved);
}

fn asked(kind: &str, status: &str, second: u32, closed: Option<u32>) -> Value {
    let at = |second: u32| format!("2026-12-07T10:00:{second:02}.000Z");
    json!({"id": format!("req-{second}"), "kind": kind, "status": status,
           "createdAt": at(second), "resolvedAt": closed.map(at)})
}

#[test]
fn closing_one_of_two_requests_maps_to_what_the_turn_still_waits_for() {
    let question = asked("user_input", "pending", 6, None);
    let both = vec![asked("command", "pending", 5, None), question.clone()];
    let (facts, cursor) =
        map_snapshot(&live(), &thread(2, vec![run(1, "running", 0, false)], both));
    assert_eq!(kinds(&facts), ["turn_start", "permission_required"]);
    let one = vec![asked("command", "resolved", 5, Some(9)), question];
    let (facts, _) = map_snapshot(&cursor, &thread(3, vec![run(1, "running", 0, false)], one));
    assert_eq!(
        kinds(&facts),
        ["turn_start", "permission_required", "awaiting_input"]
    );
    assert_eq!(facts[2].at, "2026-12-07T10:00:09.000Z");
}

#[test]
fn a_waiting_turn_waits_for_its_open_request() {
    for (kind, fact) in [
        ("command", "permission_required"),
        ("user_input", "awaiting_input"),
    ] {
        let request = asked(kind, "pending", 5, None);
        let (facts, _) = map_snapshot(
            &live(),
            &thread(2, vec![run(1, "waiting", 0, false)], vec![request]),
        );
        assert_eq!(kinds(&facts), ["turn_start", fact], "{kind}");
    }
}

#[test]
fn two_turns_between_polls_are_both_recorded_in_order() {
    let cursor = WatchCursor {
        ordinal: 1,
        sequence: Some(3),
        started: true,
    };
    let snapshot = thread(
        9,
        vec![run(1, "completed", 0, true), run(2, "completed", 1, true)],
        vec![],
    );
    let (facts, next) = map_snapshot(&cursor, &snapshot);
    assert_eq!(
        kinds(&facts),
        ["turn_start", "turn_complete", "turn_start", "turn_complete"]
    );
    assert!(facts[1].at < facts[2].at);
    assert_eq!(next.ordinal, 3);
    assert_eq!(next.sequence, Some(9));
}

#[test]
fn the_current_run_finishing_with_an_unchanged_ordinal_is_mapped() {
    let (_, cursor) = map_snapshot(
        &live(),
        &thread(4, vec![run(1, "running", 0, false)], vec![]),
    );
    assert_eq!(cursor.ordinal, 1);
    let (facts, next) = map_snapshot(
        &cursor,
        &thread(5, vec![run(1, "completed", 0, true)], vec![]),
    );
    assert_eq!(facts.last().unwrap().kind, "turn_complete");
    assert_eq!(next.ordinal, 2);
}

#[test]
fn an_unchanged_sequence_maps_nothing_and_keeps_the_cursor() {
    let snapshot = thread(4, vec![run(1, "running", 0, false)], vec![]);
    let (_, cursor) = map_snapshot(&live(), &snapshot);
    let (facts, again) = map_snapshot(&cursor, &snapshot);
    assert!(facts.is_empty());
    assert_eq!(again, cursor);
}

#[test]
fn the_same_snapshot_maps_to_the_same_times_every_time() {
    let snapshot = recorded("codex-approval-after.json");
    let (first, _) = map_snapshot(&live(), &snapshot);
    let (second, _) = map_snapshot(&live(), &snapshot);
    assert_eq!(first, second);
}

#[test]
fn a_turn_queued_behind_an_active_one_has_not_begun() {
    // kill-th-kill: 1 cancelled, 2 running, 3 queued.
    let (facts, next) = map_snapshot(&live(), &recorded("kill-th-kill.json"));
    assert_eq!(kinds(&facts), ["turn_start", "turn_complete", "turn_start"]);
    assert_eq!(next.ordinal, 2);
}

#[test]
fn a_phone_stop_is_a_finished_turn_not_an_end() {
    let (facts, next) = map_snapshot(
        &live(),
        &thread(6, vec![run(1, "interrupted", 0, true)], vec![]),
    );
    assert_eq!(facts.last().unwrap().kind, "turn_complete");
    assert!(facts.iter().all(|fact| fact.kind != "session_end"));
    assert_eq!(next.ordinal, 2);
}

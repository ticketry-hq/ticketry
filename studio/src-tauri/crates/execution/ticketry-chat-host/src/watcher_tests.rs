use std::sync::atomic::Ordering;

use sea_orm::ConnectionTrait;
use serde_json::{json, Value};

use super::*;
use crate::command_journal::CommandJournal;
use crate::test_chat_fake::ChatFixture;

const HOUR: Duration = Duration::from_secs(3600);

/// T3's clock in these tests: a day ahead, so every T3 time is later than
/// the stamps Ticketry writes while preparing the launch.
static BASE: std::sync::LazyLock<chrono::DateTime<chrono::Utc>> = std::sync::LazyLock::new(|| {
    let now = chrono::Utc::now() + chrono::Duration::days(1);
    chrono::DateTime::from_timestamp(now.timestamp(), 0).unwrap()
});

fn t3(minute: i64, second: i64, millis: i64) -> String {
    let at = *BASE
        + chrono::Duration::minutes(minute)
        + chrono::Duration::seconds(second)
        + chrono::Duration::milliseconds(millis);
    at.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn stored(t3_time: &str) -> String {
    ticketry_runs::normalize_timestamp(t3_time).unwrap()
}

/// A settled chat run and its thread.
async fn launched(fixture: &ChatFixture, request: &str) -> (String, String) {
    let prepared = fixture.prepare(request, "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    (run, thread)
}

fn turn(ordinal: i64, status: &str, minute: i64, done: bool) -> Value {
    json!({
        "id": format!("run:{ordinal}"), "ordinal": ordinal, "status": status,
        "requestedAt": t3(minute, 0, 0),
        "startedAt": t3(minute, 1, 0),
        "completedAt": if done { json!(t3(minute, 30, 0)) } else { Value::Null },
    })
}

fn request(status: &str, created: &str, resolved: Option<&str>) -> Value {
    json!({"id": "req-1", "kind": "command", "status": status,
           "responseCapability": {"type": if status == "cancelled" { "not_resumable" } else { "live" }},
           "createdAt": created, "resolvedAt": resolved})
}

fn set(fixture: &ChatFixture, thread: &str, runs: Vec<Value>, requests: Vec<Value>) {
    fixture.chat.edit_thread(thread, |projection| {
        projection["runs"] = json!(runs);
        projection["runtimeRequests"] = json!(requests);
    });
}

async fn column(fixture: &ChatFixture, run: &str, column: &str) -> Option<String> {
    fixture
        .text(&format!(
            "SELECT {column} FROM agent_runs WHERE id = '{run}'"
        ))
        .await
}

async fn events(fixture: &ChatFixture, run: &str, kind: &str) -> i64 {
    fixture
        .count(&format!(
            "SELECT COUNT(*) FROM runs_status_events WHERE agent_run_id = '{run}' AND event_kind = '{kind}'"
        ))
        .await
}

/// Records Ticketry's End as `update_agent_run` does: the fact and the
/// cleanup row in one transaction, with no T3 call.
async fn end_by_ticketry(fixture: &ChatFixture, run: &str) {
    fixture.end(run).await;
}

async fn eventually(mut check: impl AsyncFnMut() -> bool) {
    for _ in 0..200 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("condition never held");
}

#[tokio::test]
async fn ready_runs_recovery_then_a_reconcile_poll_and_nothing_before() {
    let fixture = ChatFixture::start().await;
    let (live, thread) = launched(&fixture, "req-live").await;
    let (ended, _) = launched(&fixture, "req-ended").await;
    end_by_ticketry(&fixture, &ended).await;
    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true)],
        vec![],
    );

    let (status, receiver) = watch::channel(ChatHostStatus::Unreachable);
    let runtime =
        ChatWatcherRuntime::start_with(Watcher::new(fixture.host.clone()), receiver, HOUR, HOUR);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        column(&fixture, &live, "lifecycle_state").await.as_deref(),
        Some("working")
    );
    assert_eq!(
        fixture.chat.interrupts.load(Ordering::SeqCst),
        0,
        "not Ready: no calls"
    );

    status.send(ChatHostStatus::Ready).unwrap();
    eventually(async || {
        column(&fixture, &live, "lifecycle_state").await.as_deref() == Some("turn_complete")
    })
    .await;
    assert_eq!(
        fixture.chat.interrupts.load(Ordering::SeqCst),
        1,
        "recovery drained the end"
    );
    assert!(CommandJournal::pending_cleanups(&fixture.database)
        .await
        .unwrap()
        .is_empty());
    runtime.shutdown().await;
}

#[tokio::test]
async fn a_phone_stop_finishes_the_turn_and_keeps_the_run_live() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    set(
        &fixture,
        &thread,
        vec![turn(1, "interrupted", 1, true)],
        vec![],
    );
    Watcher::new(fixture.host.clone()).reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("turn_complete")
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None);
}

#[tokio::test]
async fn two_turns_between_polls_are_both_recorded_and_a_repeat_adds_nothing() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    let watcher = Watcher::new(fixture.host.clone());
    let before = events(&fixture, &run, "agent_run.lifecycle").await;
    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true), turn(2, "completed", 2, true)],
        vec![],
    );
    let pass = watcher.reconcile_once().await;
    assert_eq!(pass.facts, 3, "{pass:?}: done, working, done");
    assert_eq!(
        events(&fixture, &run, "agent_run.lifecycle").await,
        before + 3
    );
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT t3_watch_ordinal FROM agent_runs WHERE id = '{run}'"
            ))
            .await,
        3
    );

    assert_eq!(watcher.reconcile_once().await.facts, 0, "same sequence");
    fixture.chat.edit_thread(&thread, |_| {});
    assert_eq!(
        watcher.reconcile_once().await.facts,
        0,
        "new sequence, same facts"
    );
    assert_eq!(
        events(&fixture, &run, "agent_run.lifecycle").await,
        before + 3
    );
}

#[tokio::test]
async fn an_approval_then_resume_is_accepted_after_awaiting_input() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    let watcher = Watcher::new(fixture.host.clone());
    let pending = request("pending", &t3(1, 10, 0), None);
    set(
        &fixture,
        &thread,
        vec![turn(1, "running", 1, false)],
        vec![pending],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("needs_input")
    );
    let resolved = request("resolved", &t3(1, 10, 0), Some(t3(1, 20, 0).as_str()));
    set(
        &fixture,
        &thread,
        vec![turn(1, "running", 1, false)],
        vec![resolved],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("working")
    );
    assert_eq!(
        column(&fixture, &run, "lifecycle_updated_at")
            .await
            .as_deref(),
        Some(stored(&t3(1, 20, 0))).as_deref()
    );
}

#[tokio::test]
async fn a_sidecar_stop_during_an_approval_ends_nothing_and_the_lost_approval_completes() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    let watcher = Watcher::new(fixture.host.clone());
    let pending = request("pending", &t3(1, 10, 0), None);
    set(
        &fixture,
        &thread,
        vec![turn(1, "running", 1, false)],
        vec![pending],
    );
    watcher.reconcile_once().await;

    fixture.chat.unreadable.store(true, Ordering::SeqCst);
    let pass = watcher.reconcile_once().await;
    assert_eq!((pass.facts, pass.ended), (0, 0));
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("needs_input")
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None);

    fixture.chat.unreadable.store(false, Ordering::SeqCst);
    let lost = request("cancelled", &t3(1, 10, 0), Some(t3(3, 0, 0).as_str()));
    let mut cancelled = turn(1, "cancelled", 1, false);
    cancelled["completedAt"] = json!(t3(3, 0, 10));
    set(&fixture, &thread, vec![cancelled], vec![lost]);
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("turn_complete")
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None);
}

#[tokio::test]
async fn a_turn_started_on_an_ended_chat_marks_outside_activity_once() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    let mut first = turn(1, "running", 1, false);
    first["requestedAt"] = json!("2026-01-01T00:00:00.000Z");
    set(&fixture, &thread, vec![first.clone()], vec![]);
    let watcher = Watcher::new(fixture.host.clone());
    watcher.reconcile_once().await;
    end_by_ticketry(&fixture, &run).await;
    assert_eq!(
        watcher.poll_ended().await.marked,
        0,
        "the ended turn is not outside activity"
    );

    first["status"] = json!("interrupted");
    let later = turn(2, "running", 9, false);
    set(&fixture, &thread, vec![first, later], vec![]);
    assert_eq!(watcher.poll_ended().await.marked, 1);
    assert_eq!(
        column(&fixture, &run, "t3_outside_activity_at")
            .await
            .as_deref(),
        Some(t3(9, 0, 0)).as_deref()
    );
    assert_eq!(
        events(&fixture, &run, "agent_run.terminal_activity").await,
        1
    );
    let payload = fixture
        .text(&format!(
            "SELECT payload FROM runs_status_events WHERE agent_run_id = '{run}' AND event_kind = 'agent_run.terminal_activity'"
        ))
        .await
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["type"], "outside_activity");
    assert_eq!(payload["run"]["agent_run_id"], json!(run));

    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET t3_outside_activity_at = NULL WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    fixture.chat.edit_thread(&thread, |_| {});
    assert_eq!(
        watcher.poll_ended().await.marked,
        0,
        "an acknowledged turn stays acknowledged"
    );
    assert_eq!(column(&fixture, &run, "t3_outside_activity_at").await, None);
}

#[tokio::test]
async fn a_waiting_turn_remapped_adds_no_event_and_keeps_its_state() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    let watcher = Watcher::new(fixture.host.clone());
    set(
        &fixture,
        &thread,
        vec![turn(1, "waiting", 1, false)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("needs_input")
    );
    let before = events(&fixture, &run, "agent_run.lifecycle").await;
    fixture.chat.edit_thread(&thread, |_| {});
    assert_eq!(
        watcher.reconcile_once().await.facts,
        0,
        "same turn, remapped"
    );
    assert_eq!(events(&fixture, &run, "agent_run.lifecycle").await, before);
    assert_eq!(
        column(&fixture, &run, "lifecycle_state").await.as_deref(),
        Some("needs_input")
    );
}

#[path = "watcher_end_tests.rs"]
mod end;

#[path = "watcher_cadence_tests.rs"]
mod cadence;

#[path = "watcher_first_turn_tests.rs"]
mod first_turn;

#[path = "watcher_reopen_tests.rs"]
mod reopen;

#[path = "watcher_ended_settlement_tests.rs"]
mod ended_settlement;

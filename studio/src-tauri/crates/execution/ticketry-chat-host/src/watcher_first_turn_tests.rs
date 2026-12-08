//! The watcher runs the first-turn check when a ticket chat's first T3 run
//! reaches a final status, and again on every poll while the agent has not
//! reached Ticketry; a Conversation is never checked.

use super::*;
use crate::first_turn_check::{FOLDER_MISMATCH, UNREACHED_REASON};

async fn launched_ticket(fixture: &ChatFixture, request: &str) -> (String, String) {
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = column(fixture, &run, "t3_thread_id").await.unwrap();
    (run, thread)
}

/// A ticket chat whose first turn ended with no handshake: marked
/// unreached and pending after one poll.
async fn unreached_ticket(fixture: &ChatFixture, watcher: &Watcher) -> (String, String) {
    let (run, thread) = launched_ticket(fixture, "req-ticket").await;
    set(
        fixture,
        &thread,
        vec![turn(1, "completed", 1, true)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(fixture, &run, "attention_reason").await.as_deref(),
        Some(UNREACHED_REASON)
    );
    assert!(column(fixture, &run, "t3_first_turn_pending_at")
        .await
        .is_some());
    (run, thread)
}

#[tokio::test]
async fn watcher_first_turn_without_a_handshake_says_unreached() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launched_ticket(&fixture, "req-ticket").await;
    let watcher = Watcher::new(fixture.host.clone());

    set(
        &fixture,
        &thread,
        vec![turn(1, "running", 1, false)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "attention_reason").await,
        None,
        "first run still going"
    );
    assert_eq!(
        column(&fixture, &run, "t3_first_turn_pending_at").await,
        None
    );

    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "attention_reason").await.as_deref(),
        Some(UNREACHED_REASON)
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None, "not ended");
}

#[tokio::test]
async fn watcher_first_turn_unreached_survives_the_next_turn() {
    let fixture = ChatFixture::start_ticketed().await;
    let watcher = Watcher::new(fixture.host.clone());
    let (run, thread) = unreached_ticket(&fixture, &watcher).await;

    // The person sends another message: its lifecycle facts clear the
    // reason, and the same poll's check sets it again.
    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true), turn(2, "running", 2, false)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "attention_reason").await.as_deref(),
        Some(UNREACHED_REASON),
        "still unreached while the second turn runs"
    );
    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true), turn(2, "completed", 2, true)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "attention_reason").await.as_deref(),
        Some(UNREACHED_REASON),
        "still unreached after the second turn"
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None);
}

#[tokio::test]
async fn watcher_first_turn_late_handshake_from_the_worktree_clears_it() {
    let fixture = ChatFixture::start_ticketed().await;
    let watcher = Watcher::new(fixture.host.clone());
    let (run, _thread) = unreached_ticket(&fixture, &watcher).await;
    let cleared_before = cleared_events(&fixture, &run).await;
    let resolved = std::path::Path::new(&fixture.folder())
        .canonicalize()
        .unwrap();
    ticketry_runs::record_first_mcp_handshake(
        &fixture.database,
        &run,
        Some(resolved.to_str().unwrap()),
    )
    .await
    .unwrap();

    // No new turn: the pending check runs on the next poll anyway.
    watcher.reconcile_once().await;
    assert_eq!(column(&fixture, &run, "attention_reason").await, None);
    assert_eq!(
        column(&fixture, &run, "t3_first_turn_pending_at").await,
        None
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None);
    assert_eq!(cleared_events(&fixture, &run).await, cleared_before + 1);
}

#[tokio::test]
async fn watcher_first_turn_late_handshake_from_another_folder_ends_it() {
    let fixture = ChatFixture::start_ticketed().await;
    let watcher = Watcher::new(fixture.host.clone());
    let (run, _thread) = unreached_ticket(&fixture, &watcher).await;
    let elsewhere = tempfile::tempdir().unwrap();
    ticketry_runs::record_first_mcp_handshake(
        &fixture.database,
        &run,
        Some(elsewhere.path().to_str().unwrap()),
    )
    .await
    .unwrap();

    watcher.reconcile_once().await;
    assert!(column(&fixture, &run, "ended_at").await.is_some());
    assert_eq!(
        column(&fixture, &run, "error").await.as_deref(),
        Some(FOLDER_MISMATCH)
    );
    assert_eq!(
        column(&fixture, &run, "t3_first_turn_pending_at").await,
        None
    );
}

/// Lifecycle events that carry no attention reason.
async fn cleared_events(fixture: &ChatFixture, run: &str) -> i64 {
    fixture
        .count(&format!(
            "SELECT COUNT(*) FROM runs_status_events
             WHERE agent_run_id = '{run}' AND event_kind = 'agent_run.lifecycle'
               AND json_extract(payload, '$.attentionReason') IS NULL"
        ))
        .await
}

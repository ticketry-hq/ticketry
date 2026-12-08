//! Cleanup across a sidecar restart (Phase 3 S7 live finding): a run T3 left
//! active from before its restart has no process to settle it, and a run
//! server name a thread in T3's store still switches on is never handed out
//! to a new run, so a fresh Ticketry database never adopts an old thread as
//! its run's child.

use std::sync::atomic::Ordering;
use std::time::Duration;

use sea_orm::{ConnectionTrait, TransactionTrait};

use super::*;
use crate::launch_recovery::ChatLaunchRecovery;
use crate::run_servers::allocate_in;
use crate::test_chat_fake::ChatFixture;
use crate::test_store;

async fn launched_and_ended(fixture: &ChatFixture, request: &str) -> String {
    launched_and_ended_with(fixture, request, "running").await
}

/// Launches a run whose first turn T3 reports `status`, then ends it.
async fn launched_and_ended_with(fixture: &ChatFixture, request: &str, status: &str) -> String {
    *fixture.chat.turn_status.lock().unwrap() = Some(status.to_owned());
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    ticketry_runs::end_chat_run(
        &fixture.database,
        &run,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    run
}

async fn confirm(fixture: &ChatFixture, run: &str) -> CleanupConfirmation {
    let endpoint = fixture.host.ready_endpoint().unwrap();
    confirm_cleanup(&fixture.host, &endpoint, run, Duration::from_millis(300))
        .await
        .unwrap()
}

/// The fake's turns are requested at 2026-12-07T10:00:00Z.
#[tokio::test]
async fn a_turn_still_queued_from_before_the_sidecar_restarted_counts_as_stopped() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-orphan", "queued").await;
    // T3 restored the turn as queued and nothing settles it any more.
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture.sidecar_started("2026-12-07T11:00:00.000Z");

    assert_eq!(confirm(&fixture, &run).await, CleanupConfirmation::Done);
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref(),
        Some("confirmed")
    );
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
}

/// A turn T3 reported running before the restart may still have an agent
/// behind it: it is interrupted and waited for, never assumed stopped.
#[tokio::test]
async fn a_turn_running_from_before_the_sidecar_restarted_is_still_waited_for() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended(&fixture, "req-running").await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture.sidecar_started("2026-12-07T11:00:00.000Z");

    assert!(matches!(
        confirm(&fixture, &run).await,
        CleanupConfirmation::Pending(_)
    ));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_turn_requested_since_the_sidecar_started_is_still_waited_for() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-current", "queued").await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture.sidecar_started("2026-12-07T09:00:00.000Z");

    assert!(matches!(
        confirm(&fixture, &run).await,
        CleanupConfirmation::Pending(_)
    ));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_name_an_old_thread_still_switches_on_is_never_handed_out_again() {
    let fixture = ChatFixture::start_ticketed().await;
    // A thread from an earlier Ticketry database switches `ticketry-r1` on;
    // that server is long gone from T3's settings.
    fixture
        .chat
        .add_child("thread-from-before", Some("ticketry-r1"));
    fixture.host.names.clear();
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
    assert!(fixture.host.names.is_set());

    test_store::insert_chat_run(&fixture.database, "new-run", "env-fake", None).await;
    let transaction = fixture.database.begin().await.unwrap();
    let next = allocate_in(&transaction, "new-run", &fixture.host.names)
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(next.name, "ticketry-r2");
}

/// Live polls give a cleanup up after `LIVE_CLEANUP_RETRIES`; the slow
/// tick's recovery pass still takes it, so a row left `interrupted` is not
/// wedged once its thread can be stopped.
#[tokio::test]
async fn a_cleanup_past_the_live_retries_is_confirmed_by_the_slow_tick() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-exhausted", "queued").await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE t3_cleanup_journal SET state = 'interrupted', attempts = {}",
            crate::command_journal::LIVE_CLEANUP_RETRIES + 1
        ))
        .await
        .unwrap();
    fixture.sidecar_started("2026-12-07T11:00:00.000Z");

    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
    assert_eq!(
        fixture
            .text(&format!(
                "SELECT state FROM t3_cleanup_journal WHERE agent_run_id = '{run}'"
            ))
            .await
            .as_deref(),
        Some("confirmed")
    );
}

//! Cleanup across a sidecar restart (Phase 3 S7 live finding). T3's restart
//! recovery puts a run it found in flight back as `queued` with
//! `queueHeld: true`; nothing starts a held run but a person's send, so a
//! held run that never started counts as stopped. No wall clock decides it.
//! And a run server name a thread in T3's store still names, switched on or
//! off, is never handed out to a new run, so a fresh Ticketry database never
//! adopts an old thread as its run's child.

use std::sync::atomic::Ordering;
use std::time::Duration;

use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;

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

/// T3's restart recovery holds every queued turn, as after a SIGKILL.
fn hold_queued_turns(fixture: &ChatFixture) {
    for thread in fixture.chat.threads.lock().unwrap().values_mut() {
        for turn in thread["runs"].as_array_mut().into_iter().flatten() {
            turn["queueHeld"] = json!(true);
        }
    }
}

async fn confirm(fixture: &ChatFixture, run: &str) -> CleanupConfirmation {
    let endpoint = fixture.host.ready_endpoint().unwrap();
    confirm_cleanup(&fixture.host, &endpoint, run, Duration::from_millis(300))
        .await
        .unwrap()
}

#[tokio::test]
async fn a_held_queued_turn_that_never_started_counts_as_stopped() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-orphan", "queued").await;
    // T3 restored the turn queued and held; nothing settles it any more.
    hold_queued_turns(&fixture);
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);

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

/// The host clock stepped back after the sidecar started: by wall clock the
/// queued turn predates the start, yet the live sidecar will still start an
/// unheld queued turn once the one before it ends.
#[tokio::test]
async fn an_unheld_queued_turn_is_waited_for_whatever_the_clocks_say() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-clock-step", "queued").await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture.sidecar_started("2026-12-07T11:00:00.000Z");

    assert!(matches!(
        confirm(&fixture, &run).await,
        CleanupConfirmation::Pending(_)
    ));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

/// A turn T3 reported running before the restart may still have an agent
/// behind it: it is interrupted and waited for, never assumed stopped.
#[tokio::test]
async fn a_turn_running_from_before_the_sidecar_restarted_is_still_waited_for() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended(&fixture, "req-running").await;
    hold_queued_turns(&fixture);
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture.sidecar_started("2026-12-07T11:00:00.000Z");

    assert!(matches!(
        confirm(&fixture, &run).await,
        CleanupConfirmation::Pending(_)
    ));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

/// A held turn that had started before the restart is waited for too.
#[tokio::test]
async fn a_held_turn_that_had_started_is_still_waited_for() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-started", "queued").await;
    hold_queued_turns(&fixture);
    for thread in fixture.chat.threads.lock().unwrap().values_mut() {
        thread["runs"][0]["startedAt"] = json!("2026-12-07T10:00:01.000Z");
    }
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);

    assert!(matches!(
        confirm(&fixture, &run).await,
        CleanupConfirmation::Pending(_)
    ));
}

async fn next_name_after_reconcile(fixture: &ChatFixture) -> String {
    fixture.host.names.clear();
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
    assert!(fixture.host.names.is_set());
    test_store::insert_chat_run(&fixture.database, "new-run", "env-fake", None).await;
    let transaction = fixture.database.begin().await.unwrap();
    let next = allocate_in(&transaction, "new-run", &fixture.host.names)
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    next.name
}

#[tokio::test]
async fn a_name_an_old_thread_still_switches_on_is_never_handed_out_again() {
    let fixture = ChatFixture::start_ticketed().await;
    // A thread from an earlier Ticketry database switches `ticketry-r1` on;
    // that server is long gone from T3's settings.
    fixture
        .chat
        .add_child("thread-from-before", Some("ticketry-r1"));
    assert_eq!(next_name_after_reconcile(&fixture).await, "ticketry-r2");
}

/// Cleanup switches the run thread's server off; the thread still names it.
#[tokio::test]
async fn a_name_an_old_thread_switched_off_is_never_handed_out_again() {
    let fixture = ChatFixture::start_ticketed().await;
    fixture
        .chat
        .add_child("thread-from-before", Some("ticketry-r1"));
    fixture.chat.edit_thread("thread-from-before", |thread| {
        thread["thread"]["toolOverrides"]["mcpServers"]["ticketry-r1"] = json!(false);
    });
    assert_eq!(next_name_after_reconcile(&fixture).await, "ticketry-r2");
}

/// Live polls give a cleanup up after `LIVE_CLEANUP_RETRIES`; the slow
/// tick's recovery pass still takes it, so a row left `interrupted` is not
/// wedged once its thread can be stopped.
#[tokio::test]
async fn a_cleanup_past_the_live_retries_is_confirmed_by_the_slow_tick() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched_and_ended_with(&fixture, "req-exhausted", "queued").await;
    hold_queued_turns(&fixture);
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE t3_cleanup_journal SET state = 'interrupted', attempts = {}",
            crate::command_journal::LIVE_CLEANUP_RETRIES + 1
        ))
        .await
        .unwrap();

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

//! Keyed follow-ups: one dispatch per key, answered from the journal once a
//! row exists, and resent once by recovery after a lost send.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ticketry_launch::{Delivery, RunHost, RunHostError};

use super::wait_for_idle;
use crate::command_journal::CommandJournal;
use crate::launch_recovery::ChatLaunchRecovery;
use crate::test_chat_fake::ChatFixture;

/// A launched Conversation whose first turn has finished, and its thread.
async fn idle_run(fixture: &ChatFixture) -> (String, String) {
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    fixture.chat.complete_turn(&thread);
    (run, thread)
}

fn dispatches(fixture: &ChatFixture) -> usize {
    fixture.chat.dispatches.load(Ordering::SeqCst)
}

/// How many times T3's thread holds `message_id`.
fn held(fixture: &ChatFixture, thread: &str, message_id: &str) -> usize {
    let threads = fixture.chat.threads.lock().unwrap();
    threads[thread]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| message["id"] == message_id)
        .count()
}

async fn keyed_rows(fixture: &ChatFixture, key: &str) -> i64 {
    fixture
        .count(&format!(
            "SELECT COUNT(*) FROM t3_thread_commands WHERE delivery_key = '{key}'"
        ))
        .await
}

#[tokio::test]
async fn two_deliveries_with_one_key_send_one_dispatch() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = idle_run(&fixture).await;
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::Sent)
    );
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::Sent)
    );
    assert_eq!(dispatches(&fixture), 1);
    assert_eq!(keyed_rows(&fixture, "root-1").await, 1);
    fixture.chat.complete_turn(&thread);
    assert_eq!(
        fixture.host.deliver(&run, "and more", "root-2").await,
        Ok(Delivery::Sent),
        "another key is another delivery"
    );
    assert_eq!(dispatches(&fixture), 2);
}

#[tokio::test]
async fn a_pending_key_answers_in_flight_at_once_and_sends_nothing() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = idle_run(&fixture).await;
    fixture.chat.lose_dispatch.store(true, Ordering::SeqCst);
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::InFlight)
    );
    // The thread is busy again and the host is down: neither is waited on.
    fixture.chat.edit_thread(&thread, |thread| {
        thread["runs"][0]["status"] = "running".into()
    });
    fixture.host_went_down();
    let asked = Instant::now();
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::InFlight)
    );
    assert!(asked.elapsed() < Duration::from_secs(2), "answered at once");
    assert_eq!(dispatches(&fixture), 1);
    assert_eq!(keyed_rows(&fixture, "root-1").await, 1);
}

#[tokio::test]
async fn a_rejected_key_answers_rejected_without_sending() {
    let fixture = ChatFixture::start().await;
    let (run, _) = idle_run(&fixture).await;
    fixture.chat.lose_dispatch.store(true, Ordering::SeqCst);
    fixture.host.deliver(&run, "go on", "root-1").await.unwrap();
    let row = CommandJournal::dispatch_for_key(&fixture.database, &run, "root-1")
        .await
        .unwrap()
        .unwrap();
    CommandJournal::mark_rejected(&fixture.database, &row.command_id, "refused")
        .await
        .unwrap();
    fixture.chat.lose_dispatch.store(false, Ordering::SeqCst);
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::Rejected)
    );
    assert_eq!(dispatches(&fixture), 1);
}

/// The S4 gate on the chat host: a dispatch lost before T3 applied it, then
/// a restart. Recovery resends the keyed row once with its saved ids, the
/// thread holds the message once, and the key then answers Sent.
#[tokio::test]
async fn a_lost_dispatch_is_resent_once_after_a_restart() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = idle_run(&fixture).await;
    fixture.chat.lose_dispatch.store(true, Ordering::SeqCst);
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::InFlight)
    );
    let row = CommandJournal::dispatch_for_key(&fixture.database, &run, "root-1")
        .await
        .unwrap()
        .unwrap();
    let message = row.message_id.clone().unwrap();
    assert_eq!(held(&fixture, &thread, &message), 0, "T3 never got it");
    fixture.chat.lose_dispatch.store(false, Ordering::SeqCst);

    let restarted = fixture.restarted_host();
    let recovery = ChatLaunchRecovery::new(restarted.clone());
    assert_eq!(recovery.pass().await.follow_ups, 1);
    assert_eq!(recovery.pass().await.follow_ups, 0, "settled once");
    assert_eq!(dispatches(&fixture), 2, "the lost send and one resend");
    assert_eq!(held(&fixture, &thread, &message), 1, "one user message");
    let settled = CommandJournal::dispatch_for_key(&fixture.database, &run, "root-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (settled.command_id.as_str(), settled.state.as_str()),
        (row.command_id.as_str(), "accepted"),
        "the saved ids were reused"
    );
    assert_eq!(
        restarted.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::Sent)
    );
    assert_eq!(dispatches(&fixture), 2);
}

#[tokio::test]
async fn an_ended_run_takes_no_follow_up_and_journals_nothing() {
    let fixture = ChatFixture::start().await;
    let (run, _) = idle_run(&fixture).await;
    fixture.end(&run).await;
    let delivered = fixture.host.deliver(&run, "go on", "root-1").await;
    assert!(
        matches!(delivered, Err(RunHostError::Rejected { .. })),
        "{delivered:?}"
    );
    assert_eq!(keyed_rows(&fixture, "root-1").await, 0);
    assert_eq!(dispatches(&fixture), 0);
}

#[tokio::test]
async fn a_busy_thread_is_waited_on_up_to_the_bound() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{}'",
            prepared.effect.agent_run_id
        ))
        .await
        .unwrap();
    let endpoint = fixture.host.ready_endpoint().unwrap();
    let busy = wait_for_idle(&endpoint, &thread, Duration::from_millis(300)).await;
    assert!(
        matches!(busy, Err(RunHostError::Pending { .. })),
        "{busy:?}"
    );
    fixture.chat.complete_turn(&thread);
    assert_eq!(
        wait_for_idle(&endpoint, &thread, Duration::from_millis(300)).await,
        Ok(())
    );
}

/// Once the keyed row is journaled and sent, a failed settle is not "nothing
/// was journaled": the delivery answers InFlight and the row stays pending
/// for recovery, so the caller never spends the decision as a failure.
#[tokio::test]
async fn a_settle_that_fails_after_the_send_answers_in_flight() {
    use sea_orm::ConnectionTrait;
    let fixture = ChatFixture::start().await;
    let (run, _) = idle_run(&fixture).await;
    fixture
        .database
        .execute_unprepared(
            "CREATE TRIGGER refuse_settle BEFORE UPDATE ON t3_thread_commands \
             WHEN NEW.state = 'accepted' BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .await
        .unwrap();
    assert_eq!(
        fixture.host.deliver(&run, "go on", "root-1").await,
        Ok(Delivery::InFlight)
    );
    assert_eq!(dispatches(&fixture), 1);
    let row = CommandJournal::dispatch_for_key(&fixture.database, &run, "root-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.state, "pending");
}

/// A person's Run press (CDN-3634): a busy thread is not waited on. The
/// dispatch goes out at once for T3 to queue behind the turn in progress,
/// and the key still names one delivery.
#[tokio::test]
async fn a_queued_follow_up_is_sent_to_a_busy_thread_at_once() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let before = dispatches(&fixture);
    let asked = Instant::now();
    assert_eq!(
        fixture.host.queue(&run, "go on", "decision-1").await,
        Ok(Delivery::Sent)
    );
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "not held for idle"
    );
    assert_eq!(
        fixture.host.queue(&run, "go on", "decision-1").await,
        Ok(Delivery::Sent)
    );
    assert_eq!(dispatches(&fixture), before + 1);
    assert_eq!(keyed_rows(&fixture, "decision-1").await, 1);
}

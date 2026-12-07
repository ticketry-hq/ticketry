//! Each lost reply recovers to one thread and one first message; an ended or
//! never-sent launch is settled without a send; replay leaves launch rows
//! alone.

use std::sync::atomic::Ordering;

use ticketry_launch::RunHostError;

use crate::launch_recovery::ChatLaunchRecovery;
use crate::test_chat_fake::ChatFixture;
use crate::ticket_launch::RUN_ENDED_CODE;

async fn recover(fixture: &ChatFixture) {
    fixture.expire_leases().await;
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
}

async fn one_thread_one_message(fixture: &ChatFixture, run: &str) {
    let threads = fixture.chat.threads.lock().unwrap().clone();
    assert_eq!(threads.len(), 1);
    let thread = threads.values().next().unwrap();
    assert_eq!(thread["messages"].as_array().unwrap().len(), 1, "{run}");
    assert_eq!(thread["runs"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_lost_create_reply_recovers_to_one_thread_and_one_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-create").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(true, Ordering::SeqCst);
    let pending = fixture.launch_ticket(&prepared).await.unwrap_err();
    assert!(matches!(pending, RunHostError::Pending { .. }));
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(false, Ordering::SeqCst);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

#[tokio::test]
async fn a_lost_dispatch_reply_is_adopted_without_a_second_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-dispatch").await.unwrap();
    fixture
        .chat
        .drop_dispatch_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    fixture
        .chat
        .drop_dispatch_reply
        .store(false, Ordering::SeqCst);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

#[tokio::test]
async fn a_crash_after_register_re_registers_the_same_name_and_creates_once() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-register").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_register_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    fixture
        .chat
        .ticket
        .drop_register_reply
        .store(false, Ordering::SeqCst);
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    let ticket = &fixture.chat.ticket;
    assert_eq!(ticket.registers.load(Ordering::SeqCst), 2);
    assert_eq!(ticket.creates.load(Ordering::SeqCst), 1);
    let names: Vec<String> = ticket.servers.lock().unwrap().keys().cloned().collect();
    assert_eq!(names, ["ticketry-r1"]);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

#[tokio::test]
async fn replay_never_sends_a_launch_row() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-replay").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    // The sender's lease is still live, so the pass leaves the effect alone;
    // its pending first message is not a follow-up.
    let pass = ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
    assert_eq!(pass.follow_ups, 0);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE launch_step > 0 AND state = 'pending'")
            .await,
        2
    );
}

#[tokio::test]
async fn an_end_while_unsettled_then_a_restart_settles_without_a_send() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-end-restart").await.unwrap();
    fixture.claim(&prepared).await;
    ticketry_runs::end_chat_run(
        &fixture.database,
        &prepared.effect.agent_run_id,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    recover(&fixture).await;
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("failed", Some(RUN_ENDED_CODE))
    );
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_launch_that_never_saved_its_payloads_fails_retryably_without_a_send() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-unsent").await.unwrap();
    fixture.claim(&prepared).await;
    recover(&fixture).await;
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("failed", Some("chat_launch_interrupted"))
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE launch_step > 0 AND state = 'rejected'")
            .await,
        2
    );
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 0);
    // A sender that comes back finds the lease gone.
    let late = ticketry_launch::RunHost::start(&*fixture.host, fixture.ticket_start(&prepared))
        .await
        .unwrap_err();
    assert!(matches!(late, RunHostError::Pending { .. }));
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
}

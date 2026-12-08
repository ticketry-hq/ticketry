//! An End that lands before the launch settles: the launch is never sent,
//! and whatever T3 started is still interrupted.

use super::*;

async fn cleanup_state(fixture: &ChatFixture) -> Option<String> {
    fixture.text("SELECT state FROM t3_cleanup_journal").await
}

/// The run's status, end time and terminal events: what the person's End
/// wrote, which no later settlement may change.
async fn the_end(fixture: &ChatFixture, run: &str) -> (Option<String>, Option<String>, i64) {
    let row = |column: &str| format!("SELECT {column} FROM agent_runs WHERE id = '{run}'");
    (
        fixture.text(&row("status")).await,
        fixture.text(&row("ended_at")).await,
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM runs_status_events WHERE agent_run_id = '{run}'"
            ))
            .await,
    )
}

#[tokio::test]
async fn an_end_before_the_launch_was_sent_keeps_it_from_ever_being_sent() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let run = &prepared.effect.agent_run_id;
    fixture.end(run).await;
    assert_eq!(fixture.effect_state(&prepared).await, "cleanup_pending");
    let ended = the_end(&fixture, run).await;
    assert_eq!(ended.0.as_deref(), Some("terminated"));

    recovery(&fixture).pass().await;
    recovery(&fixture).pass().await;
    assert_eq!(the_end(&fixture, run).await, ended);
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.effect_state(&prepared).await, "failed");
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
}

#[tokio::test]
async fn an_end_while_a_send_holds_the_lease_waits_for_it_then_is_never_sent() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.claim(&prepared).await;
    let run = &prepared.effect.agent_run_id;
    fixture.end(run).await;
    let ended = the_end(&fixture, run).await;
    assert_eq!(
        fixture.effect_state(&prepared).await,
        "leased",
        "its sender owns it"
    );

    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.cleaned, 0, "{pass:?}: the cleanup waits for the send");
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("pending"));
    assert_eq!(
        fixture
            .count("SELECT attempts FROM t3_cleanup_journal")
            .await,
        0
    );

    fixture.expire_leases().await;
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.withdrawn, 1, "{pass:?}");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);
    assert_eq!(the_end(&fixture, run).await, ended);
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
}

#[tokio::test]
async fn a_sender_that_finds_its_run_ended_never_sends_the_launch() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.claim(&prepared).await;
    let run = &prepared.effect.agent_run_id;
    fixture.end(run).await;
    let ended = the_end(&fixture, run).await;
    let started = fixture.start_claimed(&prepared).await;
    assert!(
        matches!(started, Err(RunHostError::Rejected { .. })),
        "{started:?}"
    );
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.effect_state(&prepared).await, "cleanup_pending");
    assert_eq!(the_end(&fixture, run).await, ended);
}

#[tokio::test]
async fn an_end_refuses_follow_ups_that_were_never_answered() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    fixture
        .chat
        .drop_dispatch_reply
        .store(true, Ordering::SeqCst);
    fixture.chat.complete_turn(&thread_of(&fixture, &run).await);
    let delivery = fixture.host.deliver(&run, "and again", "root-1").await;
    assert_eq!(delivery, Ok(Delivery::InFlight), "a lost reply after journaling");
    fixture
        .chat
        .drop_dispatch_reply
        .store(false, Ordering::SeqCst);
    fixture.end(&run).await;
    recovery(&fixture).pass().await;
    assert_eq!(
        fixture.chat.dispatches.load(Ordering::SeqCst),
        1,
        "never resent"
    );
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_thread_commands WHERE kind = 'dispatch_message'")
            .await
            .as_deref(),
        Some("rejected")
    );
}

#[tokio::test]
async fn a_turn_t3_is_still_preparing_is_interrupted_before_the_cleanup_is_confirmed() {
    let fixture = ChatFixture::start().await;
    *fixture.chat.turn_status.lock().unwrap() = Some("preparing".into());
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    fixture.end(&prepared.effect.agent_run_id).await;
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.cleaned, 1, "{pass:?}");
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 1);
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
}

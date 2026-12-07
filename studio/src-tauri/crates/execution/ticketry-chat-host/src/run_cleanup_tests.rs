//! Cleanup of a ticket run: interrupt, wait for idle, override off, server
//! removed, row confirmed; pending while a step is unconfirmed or a sender
//! still holds the launch.

use std::sync::atomic::Ordering;
use std::time::Duration;

use ticketry_launch::RunHost;

use super::*;
use crate::test_chat_fake::ChatFixture;

async fn end(fixture: &ChatFixture, run: &str) {
    ticketry_runs::end_chat_run(
        &fixture.database,
        run,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
}

async fn cleanup_state(fixture: &ChatFixture) -> Option<String> {
    fixture.text("SELECT state FROM t3_cleanup_journal").await
}

async fn confirm(fixture: &ChatFixture, run: &str, wait: Duration) -> CleanupConfirmation {
    let endpoint = fixture.host.ready_endpoint().unwrap();
    confirm_cleanup(&fixture.host, &endpoint, run, wait)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_busy_thread_is_interrupted_then_its_server_is_switched_off_and_removed() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-busy").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = &prepared.effect.agent_run_id;
    end(&fixture, run).await;
    fixture.host.end_and_confirm(run).await.unwrap();
    assert!(fixture.chat.interrupts.load(Ordering::SeqCst) >= 1);
    let overrides = fixture.chat.ticket.overrides.lock().unwrap().clone();
    assert_eq!(overrides.len(), 1);
    assert_eq!(
        overrides[0]["toolOverrides"]["mcpServers"]["ticketry-r1"],
        false
    );
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
    assert!(fixture
        .text("SELECT removed_at FROM t3_run_servers WHERE server_name = 'ticketry-r1'")
        .await
        .is_some());
}

#[tokio::test]
async fn a_thread_that_never_goes_idle_leaves_the_cleanup_pending() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-stuck").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = &prepared.effect.agent_run_id;
    end(&fixture, run).await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    assert!(matches!(
        confirm(&fixture, run, Duration::from_millis(300)).await,
        CleanupConfirmation::Pending(_)
    ));
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("pending"));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_missing_thread_with_the_launch_settled_is_cleaned() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-gone").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = &prepared.effect.agent_run_id;
    end(&fixture, run).await;
    fixture.chat.threads.lock().unwrap().clear();
    assert_eq!(
        confirm(&fixture, run, Duration::ZERO).await,
        CleanupConfirmation::Done
    );
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_missing_thread_waits_for_a_live_sender_then_is_cleaned() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-held").await.unwrap();
    fixture.claim(&prepared).await;
    let run = &prepared.effect.agent_run_id;
    end(&fixture, run).await;
    assert!(matches!(
        confirm(&fixture, run, Duration::ZERO).await,
        CleanupConfirmation::Pending(_)
    ));
    // The sender comes back, sees the end at its first fence and settles.
    fixture
        .host
        .start(fixture.ticket_start(&prepared))
        .await
        .unwrap_err();
    assert_eq!(
        confirm(&fixture, run, Duration::ZERO).await,
        CleanupConfirmation::Done
    );
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
}

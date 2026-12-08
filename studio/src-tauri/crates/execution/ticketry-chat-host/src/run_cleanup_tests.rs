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

async fn launched_and_ended(fixture: &ChatFixture, request: &str) -> (String, String) {
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let endpoint = fixture.host.ready_endpoint().unwrap();
    let crate::run_threads::RunThread::Thread(thread) =
        thread_for_run(&fixture.database, endpoint.environment_id(), &run)
            .await
            .unwrap()
    else {
        panic!("a launched ticket run has its thread");
    };
    end(fixture, &run).await;
    (run, thread)
}

fn run_status(fixture: &ChatFixture, thread: &str) -> String {
    fixture.chat.threads.lock().unwrap()[thread]["runs"][0]["status"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn a_busy_run_thread_and_a_busy_child_share_one_bound() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launched_and_ended(&fixture, "req-child").await;
    fixture.chat.add_child("mcp:child", Some("ticketry-r1"));
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);

    // Both stay busy: one deadline covers them together, not one each.
    let wait = Duration::from_millis(400);
    let started = std::time::Instant::now();
    assert!(matches!(
        confirm(&fixture, &run, wait).await,
        CleanupConfirmation::Pending(_)
    ));
    let elapsed = started.elapsed();
    assert!(elapsed >= wait, "{elapsed:?}");
    assert!(
        elapsed < wait * 2 - Duration::from_millis(100),
        "{elapsed:?}"
    );
    assert_eq!(run_status(&fixture, &thread), "running");
    assert!(fixture.chat.interrupts.load(Ordering::SeqCst) >= 1);
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("pending"));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);

    fixture
        .chat
        .ignore_interrupts
        .store(false, Ordering::SeqCst);
    assert_eq!(
        confirm(&fixture, &run, wait).await,
        CleanupConfirmation::Done
    );
    assert_eq!(run_status(&fixture, "mcp:child"), "interrupted");
    assert_eq!(run_status(&fixture, &thread), "interrupted");
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn family_members_are_stopped_and_another_runs_threads_are_left_alone() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launched_and_ended(&fixture, "req-family").await;
    fixture.chat.add_child("fork-1", None);
    fixture.chat.add_family_member(&thread, "fork-1");
    fixture.chat.add_child("other-run", Some("ticketry-r9"));

    fixture.host.end_and_confirm(&run).await.unwrap();
    assert_eq!(run_status(&fixture, "fork-1"), "interrupted");
    assert_eq!(run_status(&fixture, &thread), "interrupted");
    assert_eq!(run_status(&fixture, "other-run"), "running");
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
}

#[tokio::test]
async fn children_that_cannot_be_read_leave_the_cleanup_pending() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, _) = launched_and_ended(&fixture, "req-shell").await;
    fixture.chat.shell_unreadable.store(true, Ordering::SeqCst);
    assert_eq!(
        confirm(&fixture, &run, Duration::from_millis(300)).await,
        CleanupConfirmation::Pending("the child threads could not be read")
    );
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("pending"));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_child_started_while_the_run_is_interrupted_is_found_by_the_re_read() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launched_and_ended(&fixture, "req-late-child").await;
    *fixture.chat.child_on_interrupt.lock().unwrap() =
        Some(("late-child".into(), "ticketry-r1".into()));

    assert_eq!(
        confirm(&fixture, &run, Duration::from_secs(5)).await,
        CleanupConfirmation::Done
    );
    assert_eq!(run_status(&fixture, &thread), "interrupted");
    assert_eq!(run_status(&fixture, "late-child"), "interrupted");
}

#[tokio::test]
async fn the_bound_covers_the_child_read_and_each_slow_pass() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, _) = launched_and_ended(&fixture, "req-slow").await;
    // Every shell and thread read outlasts the whole bound.
    *fixture.chat.read_delay.lock().unwrap() = Some(Duration::from_secs(2));

    let started = std::time::Instant::now();
    assert!(matches!(
        confirm(&fixture, &run, Duration::from_millis(300)).await,
        CleanupConfirmation::Pending(_)
    ));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_millis(1500), "{elapsed:?}");
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("pending"));
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_drain_confirms_only_after_a_re_read_finds_no_late_child() {
    let fixture = ChatFixture::start_ticketed().await;
    launched_and_ended(&fixture, "req-drain-late").await;
    *fixture.chat.child_on_interrupt.lock().unwrap() =
        Some(("late-child".into(), "ticketry-r1".into()));
    let recovery = crate::ChatLaunchRecovery::new(fixture.host.clone());

    assert_eq!(recovery.pass().await.cleaned, 0, "a new child was found");
    assert_eq!(run_status(&fixture, "late-child"), "interrupted");
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("interrupted"));

    assert_eq!(recovery.pass().await.cleaned, 1);
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("confirmed"));
}

// Phase 6 S1 (review P1): a run the endpoint cannot identify is unconfirmed,
// never idle; nothing is switched off or removed for it.
#[tokio::test]
async fn a_run_of_another_environment_leaves_the_cleanup_pending() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-elsewhere").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = &prepared.effect.agent_run_id;
    end(&fixture, run).await;
    use sea_orm::ConnectionTrait;
    fixture
        .database
        .execute_unprepared("UPDATE agent_runs SET t3_environment_id = 'env-other'")
        .await
        .unwrap();
    assert!(matches!(
        confirm(&fixture, run, Duration::ZERO).await,
        CleanupConfirmation::Pending(_)
    ));
    assert_eq!(cleanup_state(&fixture).await.as_deref(), Some("pending"));
    assert!(fixture.chat.ticket.overrides.lock().unwrap().is_empty());
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_run_that_cannot_be_read_leaves_the_cleanup_pending() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-unreadable").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = &prepared.effect.agent_run_id;
    end(&fixture, run).await;
    use sea_orm::ConnectionTrait;
    fixture
        .database
        .execute_unprepared(
            "PRAGMA foreign_keys = OFF; ALTER TABLE agent_runs RENAME TO agent_runs_hidden",
        )
        .await
        .unwrap();
    assert!(matches!(
        confirm(&fixture, run, Duration::ZERO).await,
        CleanupConfirmation::Pending(_)
    ));
    assert!(fixture.chat.ticket.overrides.lock().unwrap().is_empty());
    assert_eq!(fixture.chat.ticket.servers.lock().unwrap().len(), 1);
}

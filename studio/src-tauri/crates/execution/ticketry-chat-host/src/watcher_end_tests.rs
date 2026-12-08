//! The end rules: Ticketry's End and its cleanup, and the host closing a
//! thread.

use super::*;

#[tokio::test]
async fn an_end_while_the_host_is_down_is_cleaned_up_on_ready() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launched(&fixture, "req-1").await;
    let (status, receiver) = watch::channel(ChatHostStatus::Starting);
    let runtime =
        ChatWatcherRuntime::start_with(Watcher::new(fixture.host.clone()), receiver, HOUR, HOUR);
    end_by_ticketry(&fixture, &run).await;
    assert_eq!(
        column(&fixture, &run, "status").await.as_deref(),
        Some("terminated")
    );
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref(),
        Some("pending")
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 0);

    status.send(ChatHostStatus::Ready).unwrap();
    eventually(async || fixture.chat.interrupts.load(Ordering::SeqCst) == 1).await;
    eventually(async || {
        fixture
            .text("SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref()
            == Some("confirmed")
    })
    .await;
    runtime.shutdown().await;
}

#[tokio::test]
async fn an_end_while_ready_is_cleaned_up_on_the_next_live_poll() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launched(&fixture, "req-1").await;
    let (_status, receiver) = watch::channel(ChatHostStatus::Ready);
    let runtime = ChatWatcherRuntime::start_with(
        Watcher::new(fixture.host.clone()),
        receiver,
        Duration::from_millis(50),
        HOUR,
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 0);
    end_by_ticketry(&fixture, &run).await;
    eventually(async || fixture.chat.interrupts.load(Ordering::SeqCst) == 1).await;
    eventually(async || {
        CommandJournal::pending_cleanups(&fixture.database)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    runtime.shutdown().await;
}

#[tokio::test]
async fn an_unsettled_launch_whose_thread_is_missing_is_never_ended() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let run = &prepared.effect.agent_run_id;
    let pass = Watcher::new(fixture.host.clone()).reconcile_once().await;
    assert_eq!(pass.polled, 0);
    assert_eq!(column(&fixture, run, "ended_at").await, None);
}

#[tokio::test]
async fn a_settled_run_whose_thread_is_gone_is_lost() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    fixture.chat.threads.lock().unwrap().remove(&thread);
    let pass = Watcher::new(fixture.host.clone()).reconcile_once().await;
    assert_eq!(pass.ended, 1);
    assert_eq!(
        column(&fixture, &run, "status").await.as_deref(),
        Some("lost")
    );
}

#[tokio::test]
async fn archive_ends_terminated_and_delete_ends_lost() {
    let fixture = ChatFixture::start().await;
    let (archived, archived_thread) = launched(&fixture, "req-a").await;
    let (deleted, deleted_thread) = launched(&fixture, "req-d").await;
    fixture.chat.edit_thread(&archived_thread, |projection| {
        projection["thread"]["archivedAt"] = json!(t3(5, 0, 0));
    });
    fixture.chat.edit_thread(&deleted_thread, |projection| {
        projection["thread"]["deletedAt"] = json!(t3(6, 0, 0));
    });
    let pass = Watcher::new(fixture.host.clone()).reconcile_once().await;
    assert_eq!(pass.ended, 2);
    assert_eq!(
        column(&fixture, &archived, "status").await.as_deref(),
        Some("terminated")
    );
    assert_eq!(
        column(&fixture, &deleted, "status").await.as_deref(),
        Some("lost")
    );
    assert_eq!(
        column(&fixture, &archived, "ended_at").await.as_deref(),
        Some(stored(&t3(5, 0, 0))).as_deref(),
        "the host's own time"
    );
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_late_turn_carrying_ticketrys_own_message_is_not_outside_activity() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    end_by_ticketry(&fixture, &run).await;
    // The send was in flight when the person ended the run: T3 requested
    // the launch's turn after the End.
    fixture.chat.edit_thread(&thread, |projection| {
        projection["runs"][0]["requestedAt"] = json!(t3(1, 0, 0));
    });
    let watcher = Watcher::new(fixture.host.clone());
    assert_eq!(watcher.poll_ended().await.marked, 0);
    assert_eq!(column(&fixture, &run, "t3_outside_activity_at").await, None);

    let mut later = turn(2, "running", 5, false);
    later["userMessageId"] = json!("msg-typed-in-t3");
    fixture.chat.edit_thread(&thread, |projection| {
        projection["runs"].as_array_mut().unwrap().push(later);
    });
    assert_eq!(
        watcher.poll_ended().await.marked,
        1,
        "a turn T3 started itself"
    );
}

#[tokio::test]
async fn a_ticket_run_the_host_closed_reads_ending_until_its_cleanup_is_confirmed() {
    use ticketry_launch::{RunHost, RunStanding};
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-archived").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    // The agent's subagent is still busy when the person archives in T3.
    fixture.chat.add_child("sub-1", Some("ticketry-r1"));
    fixture.chat.edit_thread(&thread, |projection| {
        projection["thread"]["archivedAt"] = json!(t3(5, 0, 0));
    });

    let pass = Watcher::new(fixture.host.clone()).reconcile_once().await;
    assert_eq!(pass.ended, 1);
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref(),
        Some("pending")
    );
    assert_eq!(fixture.host.standing(&run).await.unwrap(), RunStanding::Ending);

    crate::ChatLaunchRecovery::new(fixture.host.clone())
        .pass()
        .await;
    assert_eq!(
        fixture.chat.threads.lock().unwrap()["sub-1"]["runs"][0]["status"],
        "interrupted"
    );
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
    assert_eq!(fixture.host.standing(&run).await.unwrap(), RunStanding::Ended);
}

// Phase 6 S1: a run of another chat server's environment is never ended Lost,
// never polled and never cleaned by this one.
#[tokio::test]
async fn a_run_of_another_environment_is_left_as_it_is() {
    use sea_orm::ConnectionTrait;
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-1").await;
    fixture.chat.threads.lock().unwrap().remove(&thread);
    fixture
        .database
        .execute_unprepared("UPDATE agent_runs SET t3_environment_id = 'env-other'")
        .await
        .unwrap();
    let watcher = Watcher::new(fixture.host.clone());
    let pass = watcher.reconcile_once().await;
    assert_eq!((pass.polled, pass.ended), (0, 0));
    assert_eq!(column(&fixture, &run, "ended_at").await, None);
    assert_eq!(watcher.poll_ended().await.polled, 0);
}

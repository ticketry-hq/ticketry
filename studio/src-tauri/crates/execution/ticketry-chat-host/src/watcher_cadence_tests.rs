//! The loop's cadence: the slow tick under slow live polls, Ready flaps the
//! status channel collapsed, and End cleanups retried on live polls.

use super::*;

#[tokio::test]
async fn slow_live_polls_never_starve_the_slow_tick() {
    let fixture = ChatFixture::start().await;
    let (_live, _) = launched(&fixture, "req-live").await;
    let (ended, ended_thread) = launched(&fixture, "req-ended").await;
    end_by_ticketry(&fixture, &ended).await;
    let (_status, receiver) = watch::channel(ChatHostStatus::Ready);
    let runtime = ChatWatcherRuntime::start_with(
        Watcher::new(fixture.host.clone()),
        receiver,
        Duration::from_millis(5),
        Duration::from_millis(150),
    );
    eventually(async || {
        fixture
            .text("SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref()
            == Some("confirmed")
    })
    .await;
    // Every live poll now outlasts the live interval.
    *fixture.chat.read_delay.lock().unwrap() = Some(Duration::from_millis(30));
    let mut outside = turn(2, "running", 9, false);
    outside["userMessageId"] = json!("msg-typed-in-t3");
    fixture.chat.edit_thread(&ended_thread, |projection| {
        projection["runs"].as_array_mut().unwrap().push(outside);
    });
    eventually(async || {
        column(&fixture, &ended, "t3_outside_activity_at")
            .await
            .is_some()
    })
    .await;
    runtime.shutdown().await;
}

#[tokio::test]
async fn a_ready_flap_the_status_channel_collapsed_still_runs_recovery() {
    let fixture = ChatFixture::start().await;
    let (status, receiver) = watch::channel(ChatHostStatus::Ready);
    let runtime =
        ChatWatcherRuntime::start_with(Watcher::new(fixture.host.clone()), receiver, HOUR, HOUR);
    tokio::time::sleep(Duration::from_millis(150)).await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    // Ready, then not Ready, then Ready again while the watcher was busy:
    // it is woken once and reads Ready both times.
    fixture.host_became_ready_again();
    status.send(ChatHostStatus::Ready).unwrap();
    eventually(async || fixture.chat.launches.load(Ordering::SeqCst) == 1).await;
    eventually(async || fixture.effect_state(&prepared).await == "applied").await;
    runtime.shutdown().await;
}

async fn cleanup(fixture: &ChatFixture) -> (String, i64) {
    let state = fixture
        .text("SELECT state FROM t3_cleanup_journal")
        .await
        .unwrap();
    let attempts = fixture
        .count("SELECT attempts FROM t3_cleanup_journal")
        .await;
    (state, attempts)
}

fn cadence(fixture: &ChatFixture, receiver: watch::Receiver<ChatHostStatus>) -> ChatWatcherRuntime {
    ChatWatcherRuntime::start_with(
        Watcher::new(fixture.host.clone()).with_cleanup_backoff(Duration::from_millis(60)),
        receiver,
        Duration::from_millis(10),
        HOUR,
    )
}

#[tokio::test]
async fn an_interrupted_cleanup_is_confirmed_on_a_live_poll_not_the_slow_tick() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launched(&fixture, "req-1").await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    let (_status, receiver) = watch::channel(ChatHostStatus::Ready);
    let runtime = cadence(&fixture, receiver);
    tokio::time::sleep(Duration::from_millis(100)).await;
    end_by_ticketry(&fixture, &run).await;
    eventually(async || cleanup(&fixture).await == ("interrupted".into(), 1)).await;
    fixture
        .chat
        .ignore_interrupts
        .store(false, Ordering::SeqCst);
    eventually(async || cleanup(&fixture).await.0 == "confirmed").await;
    runtime.shutdown().await;
}

#[tokio::test]
async fn a_cleanup_that_never_confirms_backs_off_to_the_slow_tick() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launched(&fixture, "req-1").await;
    fixture.chat.ignore_interrupts.store(true, Ordering::SeqCst);
    let (_status, receiver) = watch::channel(ChatHostStatus::Ready);
    let runtime = cadence(&fixture, receiver);
    tokio::time::sleep(Duration::from_millis(100)).await;
    end_by_ticketry(&fixture, &run).await;
    eventually(async || cleanup(&fixture).await.1 == 4).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(cleanup(&fixture).await, ("interrupted".into(), 4));
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 4);
    runtime.shutdown().await;
}

#[tokio::test]
async fn an_unreachable_cleanup_counts_its_tries_and_never_reruns_recovery() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launched(&fixture, "req-1").await;
    end_by_ticketry(&fixture, &run).await;
    fixture.chat.unreadable.store(true, Ordering::SeqCst);
    let (_status, receiver) = watch::channel(ChatHostStatus::Ready);
    let runtime = cadence(&fixture, receiver);
    eventually(async || cleanup(&fixture).await.1 == 4).await;
    let reads = fixture.chat.reads.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(cleanup(&fixture).await, ("pending".into(), 4));
    assert_eq!(
        fixture.chat.reads.load(Ordering::SeqCst),
        reads,
        "no read until the slow tick"
    );
    runtime.shutdown().await;
}

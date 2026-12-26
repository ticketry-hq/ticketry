//! A person's reply: sent at once to a busy agent, once per key.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::Value;
use ticketry_launch::{ConversationEntryStatus, ConversationRead, Delivery, RunHost, RunHostError};

use super::*;
use crate::command_journal::CommandJournal;
use crate::launch_recovery::ChatLaunchRecovery;
use crate::test_chat_fake::ChatFixture;

const STOP: &str =
    include_str!("../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/stop.ndjson");

fn dispatches(fixture: &ChatFixture) -> usize {
    fixture.chat.dispatches.load(Ordering::SeqCst)
}

/// Recorded and accepted by t3@0.1.14, except that the probe sent as the
/// server.
#[test]
fn a_reply_is_the_recorded_queued_message_sent_from_a_phone() {
    let recorded: Value = serde_json::from_str(STOP.lines().nth(70).unwrap()).unwrap();
    let mut payload = recorded["frame"]["payload"].clone();
    assert_eq!(payload["dispatchMode"]["type"], "queue_after_active");
    let built = person_message(
        payload["commandId"].as_str().unwrap(),
        "th-two",
        "m2-b",
        "Reply TWO.",
    );
    assert_eq!(built.tag, recorded["frame"]["tag"]);
    payload["creationSource"] = json!("mobile");
    assert_eq!(built.payload, payload);
}

#[tokio::test]
async fn a_busy_agent_gets_the_reply_at_once_and_the_chat_shows_it_waiting() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.launched_run("req-1").await;
    let asked = Instant::now();
    assert_eq!(
        fixture.host.reply(&run, "use tabs", "key-1").await,
        Ok(Delivery::Sent)
    );
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "it did not wait for the turn"
    );
    assert_eq!(dispatches(&fixture), 1);
    let ConversationRead::Changed(chat) = fixture.host.conversation(&run, None).await.unwrap()
    else {
        panic!("a first read answers");
    };
    assert!(chat.working);
    let last = chat.entries.last().unwrap();
    assert_eq!(
        (last.text.as_str(), last.status),
        ("use tabs", ConversationEntryStatus::Running)
    );
}

#[tokio::test]
async fn one_key_sends_once_and_another_key_sends_again() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.launched_run("req-1").await;
    for _ in 0..3 {
        assert_eq!(
            fixture.host.reply(&run, "go on", "key-1").await,
            Ok(Delivery::Sent)
        );
    }
    assert_eq!(dispatches(&fixture), 1);
    assert_eq!(
        fixture.host.reply(&run, "go on", "key-2").await,
        Ok(Delivery::Sent)
    );
    assert_eq!(dispatches(&fixture), 2);
}

#[tokio::test]
async fn a_lost_reply_is_in_flight_and_recovery_settles_it_without_a_second_message() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = fixture.launched_run("req-1").await;
    fixture
        .chat
        .drop_dispatch_reply
        .store(true, Ordering::SeqCst);
    assert_eq!(
        fixture.host.reply(&run, "go on", "key-1").await,
        Ok(Delivery::InFlight)
    );
    assert_eq!(
        fixture.host.reply(&run, "go on", "key-1").await,
        Ok(Delivery::InFlight)
    );
    assert_eq!(dispatches(&fixture), 1, "a repeat never sends");
    assert_eq!(
        ChatLaunchRecovery::new(fixture.host.clone())
            .pass()
            .await
            .follow_ups,
        1
    );
    assert_eq!(
        fixture.host.reply(&run, "go on", "key-1").await,
        Ok(Delivery::Sent)
    );
    let threads = fixture.chat.threads.lock().unwrap();
    let held = threads[&thread]["messages"].as_array().unwrap();
    assert_eq!(
        held.iter()
            .filter(|message| message["text"] == "go on")
            .count(),
        1
    );
}

#[tokio::test]
async fn an_ended_run_and_a_chat_t3_does_not_have_spend_no_key() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = fixture.launched_run("req-1").await;
    let held = fixture
        .chat
        .threads
        .lock()
        .unwrap()
        .remove(&thread)
        .unwrap();
    let missing = fixture.host.reply(&run, "go on", "key-1").await;
    assert!(
        matches!(missing, Err(RunHostError::Rejected { .. })),
        "{missing:?}"
    );
    fixture.chat.threads.lock().unwrap().insert(thread, held);
    assert_eq!(
        fixture.host.reply(&run, "go on", "key-1").await,
        Ok(Delivery::Sent),
        "retried"
    );

    fixture.end(&run).await;
    let ended = fixture.host.reply(&run, "and more", "key-2").await;
    assert_eq!(ended, Err(refused("The chat run ended.")));
    let row = CommandJournal::dispatch_for_key(&fixture.database, &run, "key-2")
        .await
        .unwrap();
    assert_eq!(row, None);
    assert_eq!(dispatches(&fixture), 1);
}

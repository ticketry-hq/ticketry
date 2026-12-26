//! Reading whole chats: the Phase 0 recordings through the fake T3, and the
//! rules that need more than one item.

use serde_json::{json, Value};
use ticketry_launch::{ConversationEntryKind as Kind, PersonRequestKind, RunHost};

use super::*;
use crate::conversation_snapshot::chat_from;
use crate::test_chat_fake::{recorded_answer, ChatFixture};

fn read(name: &str) -> RunConversation {
    read_from(recorded_answer(name))
}

/// A ticket's chat, whose first message Ticketry wrote.
fn read_from(answer: Value) -> RunConversation {
    conversation_from(&chat_from(answer), &FirstMessage::Generated)
}

fn lines(conversation: &RunConversation) -> Vec<(Kind, &str)> {
    conversation
        .entries
        .iter()
        .map(|entry| (entry.kind, entry.text.as_str()))
        .collect()
}

fn message(ordinal: i64, text: &str) -> Value {
    json!({"id": format!("turn-item:message:m{ordinal}"), "ordinal": ordinal, "status": "completed",
           "type": "user_message", "messageId": format!("m{ordinal}"), "text": text})
}

#[test]
fn a_finished_chat_reads_oldest_first_and_is_not_working() {
    let chat = read("codex-question-after.json");
    assert!(!chat.working);
    assert!(!chat.truncated);
    assert_eq!(chat.request, None);
    let lines = lines(&chat);
    assert_eq!(lines[0].0, Kind::Person);
    assert_eq!(lines[1], (Kind::Activity, "Workspace ready"));
    assert_eq!(lines[2], (Kind::Person, "Hello"), "the answered question");
    assert_eq!(lines[3].0, Kind::Agent);
}

#[test]
fn every_recorded_chat_can_be_read() {
    let mut asking = 0;
    for name in [
        "approval-after-th-appro.json",
        "approval-before-th-appro.json",
        "codex-approval-after.json",
        "codex-approval-before.json",
        "codex-failed.json",
        "codex-interrupted.json",
        "codex-question-before.json",
        "codex-stop-after-restart.json",
        "codex-stop-pending.json",
        "g2-a.json",
        "kill-th-kill.json",
        "question-th-quest.json",
        "stop-th-inter.json",
        "stop2-th-int2.json",
        "two-th-two.json",
    ] {
        let chat = read(name);
        assert!(chat.sequence > 0, "{name}");
        assert!(!chat.entries.is_empty(), "{name}");
        assert!(
            chat.entries.iter().all(|entry| !entry.text.is_empty()),
            "{name}"
        );
        asking += usize::from(chat.request.is_some());
        assert!(
            chat.request.is_none() || chat.working,
            "{name}: a waiting turn is still taken"
        );
    }
    assert_eq!(
        asking,
        4 + 1,
        "the two approvals, two questions and the pending stop"
    );
}

#[test]
fn a_stop_is_one_line_once_it_took_effect() {
    let chat = read("codex-interrupted.json");
    let notices: Vec<_> = lines(&chat)
        .into_iter()
        .filter(|(kind, _)| *kind == Kind::Notice)
        .collect();
    assert_eq!(notices, [(Kind::Notice, "Stopped")]);
}

/// Recorded: a message sent to a busy thread is in `messages` and holds a
/// queued run, but has no turn item until that run starts.
#[test]
fn a_message_waiting_behind_the_turn_is_the_last_line() {
    let chat = read("kill-th-kill.json");
    assert!(chat.working);
    let last = chat.entries.last().unwrap();
    assert_eq!(
        (last.kind, last.status),
        (Kind::Person, ConversationEntryStatus::Running)
    );
    assert_eq!(last.id, "turn-item:message:m-kill-cont");
    assert!(last.text.starts_with("Are you still there?"));
    let people = lines(&chat)
        .into_iter()
        .filter(|(kind, _)| *kind == Kind::Person)
        .count();
    assert_eq!(
        people, 2,
        "the host's own restart message is a notice, not a person's"
    );
}

#[test]
fn a_long_chat_keeps_its_newest_lines_and_only_a_generated_first_message_is_cut() {
    let long = "x".repeat(5000);
    let mut items: Vec<Value> = (1..=204)
        .rev()
        .map(|ordinal| message(ordinal, "hi"))
        .collect();
    items.push(message(205, &long));
    let chat = read_from(json!({"snapshotSequence": 7, "projection": {"turnItems": items}}));
    assert_eq!(
        (chat.sequence, chat.entries.len(), chat.truncated),
        (7, 200, true)
    );
    assert_eq!(chat.entries[0].id, "turn-item:message:m6");
    assert_eq!(chat.entries[199].text, long, "a later message is never cut");

    let short =
        read_from(json!({"projection": {"turnItems": [message(1, &long), message(2, "hi")]}}));
    assert!(!short.truncated);
    assert!(short.entries[0].text.len() < 1000);
}

/// Seen live: Codex asks, goes on writing, and gets the answer as a message.
#[test]
fn an_answer_handed_over_as_a_message_is_one_line_where_the_agent_got_it() {
    let asked = json!({"id": "asked", "ordinal": 2, "status": "completed",
        "type": "user_input_request", "requestId": "r:1%3A2",
        "questions": [{"id": "0", "header": "Question", "question": "Tea or coffee?", "options": []}],
        "questionAnswer": {"requestId": "r:1%3A2", "answers": {"0": "Coffee"}}});
    let says = json!({"id": "says", "ordinal": 3, "status": "completed",
        "type": "assistant_message", "text": "Tea or coffee?"});
    let handed_over = json!({"id": "handed-over", "ordinal": 4, "status": "completed",
        "startedAt": "2026-12-23T13:18:00.000Z", "type": "user_message",
        "messageId": "async-answer:r:1%3A2", "text": "Tea or coffee?\nCoffee"});
    let chat = |items: Vec<Value>| read_from(json!({"projection": {"turnItems": items}}));
    let whole = chat(vec![
        message(1, "Go"),
        asked.clone(),
        says.clone(),
        handed_over,
    ]);
    assert_eq!(
        lines(&whole),
        [
            (Kind::Person, "Go"),
            (Kind::Agent, "Tea or coffee?"),
            (Kind::Person, "Coffee")
        ]
    );
    assert_eq!(whole.entries[2].id, "handed-over");
    assert_eq!(whole.entries[2].detail.as_deref(), Some("Tea or coffee?"));

    let on_its_way = chat(vec![message(1, "Go"), asked, says]);
    assert_eq!(lines(&on_its_way)[1], (Kind::Person, "Coffee"));
}

/// Seen live: a signed-out Claude says its failure, then fails with it.
#[test]
fn a_failure_the_agent_also_said_is_one_line() {
    let said = |ordinal: i64, text: &str| {
        json!({"id": format!("said-{ordinal}"), "ordinal": ordinal, "status": "completed",
               "type": "assistant_message", "text": text})
    };
    let failed = json!({"id": "failed", "ordinal": 4, "status": "failed", "type": "error",
                        "failure": {"message": "No plan."}});
    let chat = read_from(json!({"projection": {"turnItems": [
        message(1, "Go"), said(2, "No plan."), said(3, "No plan.\n"), failed
    ]}}));
    assert_eq!(
        lines(&chat),
        [
            (Kind::Person, "Go"),
            (Kind::Agent, "No plan."),
            (Kind::Error, "No plan.")
        ],
        "only the words right before it"
    );
}

#[test]
fn an_item_this_build_cannot_read_is_left_out() {
    let odd = json!({"id": "odd", "ordinal": 2, "type": "command_execution", "input": 7});
    let chat = read_from(
        json!({"projection": {"turnItems": [message(1, "one"), odd, message(3, "three")]}}),
    );
    assert_eq!(
        lines(&chat),
        [(Kind::Person, "one"), (Kind::Person, "three")]
    );
}

#[tokio::test]
async fn a_caller_that_holds_the_newest_sequence_gets_unchanged() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = fixture.run_showing("question-th-quest.json").await;
    let ConversationRead::Changed(chat) = fixture.host.conversation(&run, None).await.unwrap()
    else {
        panic!("the first read answers");
    };
    assert_eq!(
        chat.request.as_ref().unwrap().kind,
        PersonRequestKind::Question
    );
    let after = |sequence: i64| fixture.host.conversation(&run, Some(sequence));
    assert_eq!(after(chat.sequence).await, Ok(ConversationRead::Unchanged));
    assert_eq!(
        after(chat.sequence + 1).await,
        Ok(ConversationRead::Unchanged)
    );
    assert_eq!(
        after(chat.sequence - 1).await,
        Ok(ConversationRead::Changed(chat.clone()))
    );
    fixture.chat.edit_thread(&thread, |_| {});
    let ConversationRead::Changed(newer) = after(chat.sequence).await.unwrap() else {
        panic!("the chat moved on");
    };
    assert!(newer.sequence > chat.sequence);
}

#[tokio::test]
async fn an_ended_run_is_read_while_its_thread_exists() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = fixture.run_showing("codex-question-after.json").await;
    fixture.end(&run).await;
    assert!(matches!(
        fixture.host.conversation(&run, None).await,
        Ok(ConversationRead::Changed(_))
    ));
    fixture.chat.threads.lock().unwrap().remove(&thread);
    assert!(matches!(
        fixture.host.conversation(&run, None).await,
        Err(RunHostError::Rejected { .. })
    ));
}

#[tokio::test]
async fn a_run_that_ended_while_it_asked_waits_for_nothing() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.run_showing("codex-question-before.json").await;
    fixture.end(&run).await;
    let ConversationRead::Changed(chat) = fixture.host.conversation(&run, None).await.unwrap()
    else {
        panic!("the first read answers");
    };
    assert_eq!((chat.request, chat.working), (None, false));
}

#[tokio::test]
async fn a_chat_that_cannot_be_reached_is_unavailable_and_a_terminal_run_has_none() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.run_showing("two-th-two.json").await;
    crate::test_store::insert_terminal_run(&fixture.database, "terminal").await;
    crate::test_store::insert_chat_run(&fixture.database, "elsewhere", "env-other", Some("t"))
        .await;
    let conversation = |run: &'static str| fixture.host.conversation(run, None);
    assert_eq!(
        conversation("terminal").await,
        Err(RunHostError::Unsupported)
    );
    assert_eq!(
        conversation("elsewhere").await,
        Err(RunHostError::Unavailable)
    );
    fixture
        .chat
        .unreadable
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        fixture.host.conversation(&run, None).await,
        Err(RunHostError::Unavailable)
    );
    fixture.host_went_down();
    assert_eq!(
        fixture.host.conversation(&run, None).await,
        Err(RunHostError::Unavailable)
    );
}

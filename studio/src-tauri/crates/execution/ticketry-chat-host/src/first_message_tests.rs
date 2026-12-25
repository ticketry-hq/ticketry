//! What a chat shows of the message that started it, read through the chat
//! host as the phone reads it.

use serde_json::json;
use ticketry_launch::{ConversationRead, RunHost};

use crate::test_chat_fake::ChatFixture;
use crate::test_store;

const INSTRUCTIONS: &str = "Be brief 🦀.";

/// Longer than any preview, with an end of its own.
fn request() -> String {
    format!(
        "Look at the build log.\n\n{}And tell me who broke it.",
        "error: no such file\n".repeat(100)
    )
}

/// The first line of the chat of a Conversation launched with `prompt`.
async fn shown(prompt: &str, policy_reference: Option<&str>) -> String {
    let fixture = ChatFixture::start().await;
    let prepared = fixture
        .prepare_with_policy("ask-1", prompt, "instant", policy_reference)
        .await
        .unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id;
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    first_line(&fixture, &run, &thread, prompt).await
}

/// Puts `prompt` at the start of the thread, with a reply after it, and reads it.
async fn first_line(fixture: &ChatFixture, run: &str, thread: &str, prompt: &str) -> String {
    let message = |ordinal: i64, text: &str| {
        json!({"id": format!("turn-item:message:m{ordinal}"), "ordinal": ordinal,
               "status": "completed", "type": "user_message",
               "messageId": format!("m{ordinal}"), "text": text})
    };
    fixture.chat.edit_thread(thread, |shown| {
        shown["turnItems"] = json!([message(1, prompt), message(2, &request())]);
    });
    let ConversationRead::Changed(chat) = fixture.host.conversation(run, None).await.unwrap()
    else {
        panic!("the first read answers");
    };
    assert_eq!(chat.entries[1].text, request(), "a later message is whole");
    chat.entries[0].text.clone()
}

#[tokio::test]
async fn a_conversations_first_message_is_whole() {
    assert_eq!(shown(&request(), None).await, request());
}

#[tokio::test]
async fn the_starter_instructions_before_a_first_message_are_left_out() {
    let prompt = format!("{INSTRUCTIONS}\n\n{}", request());
    let source = |offset: usize| format!("codex-instant-naming:v1:request-offset:{offset}");
    let recorded = source(INSTRUCTIONS.len() + 2);
    assert_eq!(shown(&prompt, Some(&recorded)).await, request());
}

/// A chat from before the place was recorded, or one it does not fit, shows
/// everything that was sent: the person's words are in it.
#[tokio::test]
async fn a_first_message_is_shown_with_its_instructions_when_they_cannot_be_told_apart() {
    let prompt = format!("{INSTRUCTIONS}\n\n{}", request());
    for reference in [
        None,
        Some("codex-instant-naming:v1:no-request"),
        Some("codex-instant-naming:v1:request-offset:10"),
        Some("codex-instant-naming:v1:request-offset:25"),
        Some("codex-instant-naming:v1:request-offset:999999"),
    ] {
        assert_eq!(shown(&prompt, reference).await, prompt, "{reference:?}");
    }
}

#[tokio::test]
async fn a_tickets_generated_prompt_stays_a_preview() {
    let fixture = ChatFixture::start().await;
    test_store::insert_chat_run(&fixture.database, "ticket-run", "env-fake", Some("t-1")).await;
    sea_orm::ConnectionTrait::execute_unprepared(
        &fixture.database,
        "UPDATE agent_runs SET scope = 'task' WHERE id = 'ticket-run'",
    )
    .await
    .unwrap();
    let thread = json!({"thread": {"id": "t-1"}, "runs": [], "messages": []});
    fixture
        .chat
        .threads
        .lock()
        .unwrap()
        .insert("t-1".into(), thread);
    let preview = first_line(&fixture, "ticket-run", "t-1", &request()).await;
    assert!(preview.starts_with("Look at the build log."));
    assert!(preview.ends_with('\u{2026}'));
    assert_eq!(preview.chars().count(), 601);
}

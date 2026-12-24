//! Reading and speaking in a run's chat, against a chat host that is a fake.

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::Method;
use serde_json::json;
use ticketry_launch::{
    ChatHostSlot, ConversationRead, Delivery, PermissionDecision, PersonAnswer, RunConversation,
    RunHostError,
};

use super::link_fixture::{tiny_host, Link};

fn conversation(sequence: i64) -> ConversationRead {
    ConversationRead::Changed(RunConversation {
        sequence,
        working: true,
        entries: Vec::new(),
        truncated: false,
        request: None,
    })
}

#[tokio::test]
async fn a_conversation_is_served_whole_and_then_only_when_it_changed() {
    let link = Link::on().await;
    let phone = link.paired().await;
    link.chat
        .conversations
        .lock()
        .unwrap()
        .extend([Ok(conversation(7)), Ok(ConversationRead::Unchanged)]);

    assert_eq!(
        phone.get("/runs/run-1/conversation").await,
        (
            200,
            json!({
                "sequence": 7, "working": true, "entries": [],
                "truncated": false, "request": null,
            })
        )
    );
    assert_eq!(
        phone.get("/runs/run-1/conversation?after=7").await,
        (200, json!({ "unchanged": true }))
    );
    assert_eq!(
        *link.chat.reads.lock().unwrap(),
        [("run-1".to_owned(), None), ("run-1".to_owned(), Some(7))]
    );
}

#[tokio::test]
async fn a_reply_carries_the_phones_own_key_and_says_what_became_of_it() {
    let link = Link::on().await;
    let phone = link.paired().await;
    for (outcome, told) in [
        (Delivery::Sent, "sent"),
        (Delivery::InFlight, "inFlight"),
        (Delivery::Rejected, "rejected"),
    ] {
        link.chat.deliveries.lock().unwrap().push_back(Ok(outcome));
        assert_eq!(
            phone
                .post(
                    "/runs/run-1/reply",
                    json!({ "requestId": "ask-1", "text": "Go on" })
                )
                .await,
            (200, json!({ "delivery": told }))
        );
    }
    let replies = link.chat.replies.lock().unwrap().clone();
    assert_eq!(replies.len(), 3);
    assert_eq!(
        replies[0],
        (
            "run-1".to_owned(),
            "Go on".to_owned(),
            "phone:ask-1".to_owned()
        )
    );
}

#[tokio::test]
async fn a_reply_still_goes_when_the_phone_hangs_up_while_it_is_sent() {
    let link = Link::on().await;
    let phone = link.paired().await;
    *link.chat.reply_takes.lock().unwrap() = Duration::from_millis(400);

    let hung_up = link
        .call(Method::POST, "/runs/run-1/reply")
        .bearer_auth(&phone.token)
        .json(&json!({ "requestId": "ask-1", "text": "Go on" }))
        .timeout(Duration::from_millis(100))
        .send()
        .await;
    assert!(hung_up.is_err());
    assert!(link.chat.replies.lock().unwrap().is_empty());

    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(link.chat.replies.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_answer_names_the_request_it_answers() {
    // The shape a live Codex question had: ids nested in ids, percent signs
    // and all. It must reach the chat host as it is.
    let asked = format!(
        "runtime-request:provider:codex:provider-turn:{}:native-request:async%3Acall_1:{}",
        "provider-turn%3Aprovider%3Acodex%3Anative-turn%3A".repeat(6),
        "0a1b2c3d-0000-4000-8000-000000000001",
    );
    assert!(asked.len() > 300);
    let link = Link::on().await;
    let phone = link.paired().await;
    link.chat.answered.lock().unwrap().extend([Ok(()), Ok(())]);
    for answer in [
        json!({ "answers": { "colour": "Blue" } }),
        json!({ "decision": "acceptForSession" }),
    ] {
        let body = json!({
            "requestId": "ask-1", "personRequestId": asked, "answer": answer,
        });
        assert_eq!(
            phone.post("/runs/run-1/answer", body).await,
            (200, json!({}))
        );
    }
    let answers: Vec<_> = link
        .chat
        .answers
        .lock()
        .unwrap()
        .iter()
        .map(|(_, request, answer, key)| (request.clone(), answer.clone(), key.clone()))
        .collect();
    let named = |answer| (asked.clone(), answer, "phone:ask-1".to_owned());
    assert_eq!(
        answers,
        [
            named(PersonAnswer::Answers(BTreeMap::from([(
                "colour".to_owned(),
                "Blue".to_owned()
            )]))),
            named(PersonAnswer::Decision(PermissionDecision::AcceptForSession)),
        ]
    );
}

#[tokio::test]
async fn each_refusal_of_the_chat_host_has_its_own_status() {
    let link = Link::on().await;
    let phone = link.paired().await;
    let rejected = |message: &str| RunHostError::Rejected {
        message: message.to_owned(),
    };
    for (error, status, code) in [
        (rejected("request_closed: too late"), 409, "request_closed"),
        (rejected("no"), 422, "chat_refused"),
        (RunHostError::Unavailable, 503, "chat_host_unavailable"),
        (RunHostError::Unsupported, 404, "run_not_found"),
        (
            RunHostError::Storage {
                message: "full".to_owned(),
            },
            422,
            "run_storage_failed",
        ),
        (
            RunHostError::Pending {
                message: "lost".to_owned(),
            },
            422,
            "outcome_pending",
        ),
    ] {
        link.chat.answered.lock().unwrap().push_back(Err(error));
        let (told, refused) = phone
            .post(
                "/runs/run-1/answer",
                json!({
                    "requestId": "ask-1", "personRequestId": "question-1",
                    "answer": { "decision": "accept" },
                }),
            )
            .await;
        assert_eq!((told, &refused["code"]), (status, &json!(code)));
    }
}

#[tokio::test]
async fn nonsense_never_reaches_the_chat_host() {
    let link = Link::on().await;
    let phone = link.paired().await;
    for (path, body) in [
        ("reply", json!({ "requestId": "ask-1", "text": "  " })),
        ("reply", json!({ "requestId": "", "text": "Go on" })),
        (
            "reply",
            json!({ "requestId": "ask-1", "text": "x".repeat(50_001) }),
        ),
        (
            "answer",
            json!({ "requestId": "a", "personRequestId": "q", "answer": { "answers": {} } }),
        ),
        (
            "answer",
            json!({ "requestId": "a", "personRequestId": "q", "answer": { "decision": "maybe" } }),
        ),
    ] {
        let (status, refused) = phone.post(&format!("/runs/run-1/{path}"), body).await;
        assert_eq!(status, 422, "{refused}");
        assert!(refused["code"].is_string());
    }
    assert!(link.chat.replies.lock().unwrap().is_empty());
    assert!(link.chat.answers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn without_a_chat_host_every_chat_call_says_chat_is_not_running() {
    let link = Link::with(tiny_host(ChatHostSlot::new()).await, Default::default()).await;
    let phone = link.paired().await;
    let (status, refused) = phone.get("/runs/run-1/conversation").await;
    assert_eq!(
        (status, &refused["code"]),
        (503, &json!("chat_host_unavailable"))
    );
    let (status, _) = phone
        .post(
            "/runs/run-1/reply",
            json!({ "requestId": "ask-1", "text": "Go on" }),
        )
        .await;
    assert_eq!(status, 503);
}

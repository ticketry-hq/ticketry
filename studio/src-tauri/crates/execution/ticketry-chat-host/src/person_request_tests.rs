use serde_json::{json, Value};

use super::*;
use crate::conversation_snapshot::chat_from;
use crate::test_chat_fake::recorded_answer;

fn waiting_in(name: &str) -> PersonRequest {
    waiting_request(&chat_from(recorded_answer(name)).projection).expect("a waiting request")
}

fn chat(requests: Value, items: Value) -> ChatProjection {
    chat_from(json!({"projection": {"runtimeRequests": requests, "turnItems": items}})).projection
}

fn request(id: &str, kind: &str, capability: &str, created: &str) -> Value {
    json!({"id": id, "kind": kind, "status": "pending", "createdAt": created,
           "responseCapability": {"type": capability}})
}

#[test]
fn a_claude_question_shows_its_options() {
    let request = waiting_in("question-th-quest.json");
    assert_eq!(
        (request.kind, request.answerable),
        (PersonRequestKind::Question, true)
    );
    assert_eq!(request.prompt, "Drink");
    assert!(request.decisions.is_empty());
    let [question] = request.questions.as_slice() else {
        panic!("one question: {:?}", request.questions)
    };
    assert_eq!(
        (question.id.as_str(), question.question.as_str()),
        ("Tea or coffee?", "Tea or coffee?")
    );
    assert_eq!(
        (question.header.as_deref(), question.multi_select),
        (Some("Drink"), false)
    );
    let options: Vec<_> = question
        .options
        .iter()
        .map(|o| (o.label.as_str(), o.description.clone()))
        .collect();
    assert_eq!(
        options,
        [("Tea", None), ("Coffee", None)],
        "a repeated label is no description"
    );
}

#[test]
fn a_codex_question_keeps_its_short_id_and_descriptions() {
    let request = waiting_in("codex-question-before.json");
    assert_eq!(request.questions[0].id, "greeting");
    assert_eq!(
        request.questions[0].options[0].description.as_deref(),
        Some("The greeting file says hello.")
    );
}

#[test]
fn permissions_say_what_they_want_and_take_three_decisions() {
    let all = vec![
        PermissionDecision::Accept,
        PermissionDecision::AcceptForSession,
        PermissionDecision::Decline,
    ];
    let edit = waiting_in("approval-before-th-appro.json");
    assert_eq!(
        (edit.kind, edit.answerable),
        (PersonRequestKind::Permission, true)
    );
    assert_eq!(edit.prompt, "probe-approval.txt");
    assert_eq!(edit.decisions, all);
    assert!(edit.questions.is_empty());
    let command = waiting_in("codex-approval-before.json");
    assert!(
        command.prompt.starts_with("/bin/zsh -lc \"printf 'hello'"),
        "{}",
        command.prompt
    );
    assert_eq!(command.decisions, all);
    assert_eq!(
        command.created_at.as_deref(),
        Some("2026-12-07T14:08:37.690Z")
    );
}

#[test]
fn a_permission_offers_only_the_decisions_t3_lists() {
    let items = json!([{"id": "i", "type": "approval_request", "requestId": "r",
                        "requestKind": "permission", "reason": "Open the network",
                        "options": [{"decision": "decline", "label": "No"},
                                    {"decision": "accept", "label": "Yes"}]}]);
    let request = request("r", "permission", "live", "2026-12-07T10:00:00.000Z");
    let shown = waiting_request(&chat(json!([request]), items)).unwrap();
    assert_eq!(shown.prompt, "Open the network");
    assert_eq!(
        shown.decisions,
        [PermissionDecision::Accept, PermissionDecision::Decline]
    );
}

#[test]
fn the_oldest_waiting_request_is_the_one_shown() {
    let mut closed = request("closed", "command", "live", "2026-12-07T10:00:00.000Z");
    closed["status"] = json!("resolved");
    let requests = json!([
        request("later", "command", "live", "2026-12-07T10:00:09.000Z"),
        request("first", "file-read", "live", "2026-12-07T10:00:05.000Z"),
        closed,
    ]);
    let shown = waiting_request(&chat(requests, json!([]))).unwrap();
    assert_eq!(
        (shown.id.as_str(), shown.prompt.as_str()),
        ("first", "Read a file")
    );
    assert_eq!(waiting_request(&chat(json!([]), json!([]))), None);
}

#[test]
fn a_request_the_agent_no_longer_listens_for_is_readable_not_answerable() {
    let created = "2026-12-07T10:00:00.000Z";
    let answerable = |kind: &str, capability: &str| {
        let items = json!([{"id": "i", "type": "user_input_request", "requestId": "r",
                            "questions": [{"id": "q", "question": "Which?"}]}]);
        waiting_request(&chat(
            json!([request("r", kind, capability, created)]),
            items,
        ))
        .unwrap()
        .answerable
    };
    assert!(answerable("command", "live"));
    assert!(!answerable("command", "not_resumable"));
    assert!(answerable("user_input", "live"));
    assert!(
        answerable("user_input", "message"),
        "T3 delivers the answer as a message"
    );
    assert!(
        !answerable("auth_refresh", "live"),
        "nothing a person can say from here"
    );
}

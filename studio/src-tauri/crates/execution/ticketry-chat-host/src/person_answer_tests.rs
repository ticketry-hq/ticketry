//! Answers over the recorded chats: each kind for each provider, once per
//! key, and never to a request that closed.

use std::sync::atomic::Ordering;

use ticketry_launch::{PermissionDecision, RunHost};

use super::*;
use crate::test_chat_fake::{recorded_answer, ChatFixture};

const STATUS: &str = include_str!(
    "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/status.ndjson"
);
const PHASE_3: &str =
    include_str!("../../../../../../.scratch/t3-chat-host/phase-3/probe/frames.ndjson");

fn answers(pairs: &[(&str, &str)]) -> PersonAnswer {
    PersonAnswer::Answers(
        pairs
            .iter()
            .map(|(id, text)| ((*id).to_owned(), (*text).to_owned()))
            .collect(),
    )
}

/// The one request the recorded chat `name` waits on.
fn waiting_id(name: &str) -> String {
    recorded_answer(name)["projection"]["runtimeRequests"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn sent(fixture: &ChatFixture) -> usize {
    fixture.chat.requests.sent.load(Ordering::SeqCst)
}

fn applied(fixture: &ChatFixture) -> Vec<Value> {
    fixture.chat.requests.applied.lock().unwrap().clone()
}

#[test]
fn both_answers_match_the_recordings_t3_accepted() {
    let frame = |text: &str, line: usize| {
        let entry: Value = serde_json::from_str(text.lines().nth(line - 1).unwrap()).unwrap();
        entry["frame"].clone()
    };
    for (recorded, field) in [
        (frame(STATUS, 23), "answers"),
        (frame(PHASE_3, 21), "decision"),
    ] {
        let payload = &recorded["payload"];
        let text = |key: &str| payload[key].as_str().unwrap();
        let built = respond(
            text("commandId"),
            text("threadId"),
            text("requestId"),
            (field, payload[field].clone()),
        );
        assert_eq!(built.tag, recorded["tag"]);
        assert_eq!(&built.payload, payload);
    }
}

#[tokio::test]
async fn each_kind_is_answered_in_each_providers_own_terms() {
    let accept = PersonAnswer::Decision(PermissionDecision::Accept);
    let session = PersonAnswer::Decision(PermissionDecision::AcceptForSession);
    let decline = PersonAnswer::Decision(PermissionDecision::Decline);
    let cases = [
        // Claude takes its answer under the question's text, Codex under a name.
        (
            "question-th-quest.json",
            answers(&[("Tea or coffee?", "Tea")]),
            "answers",
            json!({"Tea or coffee?": "Tea"}),
        ),
        (
            "codex-question-before.json",
            answers(&[("greeting", "Hello")]),
            "answers",
            json!({"greeting": "Hello"}),
        ),
        (
            "approval-before-th-appro.json",
            accept,
            "decision",
            json!("accept"),
        ),
        (
            "codex-approval-before.json",
            session,
            "decision",
            json!("acceptForSession"),
        ),
        (
            "codex-stop-pending.json",
            decline,
            "decision",
            json!("decline"),
        ),
    ];
    for (name, answer, field, expected) in cases {
        let fixture = ChatFixture::start().await;
        let (run, thread) = fixture.run_showing(name).await;
        let request = waiting_id(name);
        assert_eq!(
            fixture.host.answer(&run, &request, answer, "key-1").await,
            Ok(()),
            "{name}"
        );
        let applied = applied(&fixture);
        assert_eq!(applied.len(), 1, "{name}");
        assert_eq!(applied[0][field], expected, "{name}");
        assert_eq!(
            (&applied[0]["requestId"], &applied[0]["threadId"]),
            (&json!(request), &json!(thread))
        );
    }
}

#[tokio::test]
async fn one_key_is_one_command_and_a_repeat_after_a_lost_reply_is_fine() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.run_showing("question-th-quest.json").await;
    let request = waiting_id("question-th-quest.json");
    let tea = || answers(&[("Tea or coffee?", "Tea")]);
    fixture
        .chat
        .requests
        .drop_reply
        .store(true, Ordering::SeqCst);
    let lost = fixture.host.answer(&run, &request, tea(), "key-1").await;
    assert!(
        matches!(lost, Err(RunHostError::Pending { .. })),
        "{lost:?}"
    );
    fixture
        .chat
        .requests
        .drop_reply
        .store(false, Ordering::SeqCst);
    // The question is closed by now, by this very answer.
    assert_eq!(
        fixture.host.answer(&run, &request, tea(), "key-1").await,
        Ok(())
    );
    assert_eq!(applied(&fixture).len(), 1, "answered once");
    assert_eq!(sent(&fixture), 2);
    assert_eq!(
        fixture.host.answer(&run, &request, tea(), "key-2").await,
        Err(closed())
    );
    assert_eq!(applied(&fixture).len(), 1);
}

#[tokio::test]
async fn a_closed_or_unknown_request_and_one_nobody_listens_for_are_request_closed() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = fixture.run_showing("approval-after-th-appro.json").await;
    let decline = || PersonAnswer::Decision(PermissionDecision::Decline);
    let cancelled = waiting_id("approval-after-th-appro.json");
    let Err(RunHostError::Rejected { message }) = fixture
        .host
        .answer(&run, &cancelled, decline(), "key-1")
        .await
    else {
        panic!("a cancelled request is refused");
    };
    assert!(message.contains("request_closed"), "{message}");
    assert_eq!(
        fixture
            .host
            .answer(&run, "never-asked", decline(), "key-2")
            .await,
        Err(closed())
    );
    fixture.chat.edit_thread(&thread, |chat| {
        chat["runtimeRequests"][0]["status"] = json!("pending");
    });
    assert_eq!(
        fixture
            .host
            .answer(&run, &cancelled, decline(), "key-3")
            .await,
        Err(closed()),
        "still pending, but its session is gone"
    );
    assert_eq!(sent(&fixture), 0);
}

#[tokio::test]
async fn an_answer_that_loses_the_race_to_the_mac_is_request_closed() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.run_showing("codex-approval-before.json").await;
    let request = waiting_id("codex-approval-before.json");
    fixture
        .chat
        .requests
        .answered_first
        .store(true, Ordering::SeqCst);
    let accept = PersonAnswer::Decision(PermissionDecision::Accept);
    assert_eq!(
        fixture.host.answer(&run, &request, accept, "key-1").await,
        Err(closed())
    );
    assert!(applied(&fixture).is_empty());
}

#[tokio::test]
async fn an_answer_that_does_not_fit_is_refused_before_it_is_sent() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.run_showing("question-th-quest.json").await;
    let request = waiting_id("question-th-quest.json");
    for answer in [
        PersonAnswer::Decision(PermissionDecision::Accept),
        answers(&[]),
        answers(&[("Tea or coffee?", "  ")]),
        answers(&[("Tea or coffee?", "Tea"), ("Milk?", "No")]),
    ] {
        let refusal = fixture
            .host
            .answer(&run, &request, answer.clone(), "key-1")
            .await;
        let Err(RunHostError::Rejected { message }) = refusal else {
            panic!("{answer:?}: {refusal:?}");
        };
        assert!(
            !message.contains("request_closed"),
            "{message}: it can still be answered"
        );
    }
    assert_eq!(sent(&fixture), 0);
    let tea = answers(&[("Tea or coffee?", "Tea")]);
    assert_eq!(
        fixture.host.answer(&run, &request, tea, "key-1").await,
        Ok(()),
        "the key is not spent"
    );
}

#[tokio::test]
async fn an_ended_run_takes_no_answer() {
    let fixture = ChatFixture::start().await;
    let (run, _) = fixture.run_showing("question-th-quest.json").await;
    fixture.end(&run).await;
    let request = waiting_id("question-th-quest.json");
    let tea = answers(&[("Tea or coffee?", "Tea")]);
    assert_eq!(
        fixture.host.answer(&run, &request, tea, "key-1").await,
        Err(closed())
    );
    assert_eq!(sent(&fixture), 0);
}

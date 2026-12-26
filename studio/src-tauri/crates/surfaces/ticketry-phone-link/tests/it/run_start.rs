//! Starting a ticket's agent from a phone, on a real Ticketry board. Only the
//! chat host is a fake.

use serde_json::json;

use super::real_board::{module, ticket, RealBoard};

#[tokio::test]
async fn one_request_id_starts_one_chat_however_often_it_is_sent() {
    let board = RealBoard::open().await;
    let chat = &board.chat;
    let phone = board.link.paired().await;
    let ticket = ticket(&phone, &module(&phone, board.folder.path()).await).await;
    let start = |request: &str, provider: Option<&str>| {
        let body = json!({ "requestId": request, "issueId": ticket, "provider": provider });
        phone.post("/runs/start", body)
    };

    // Chat is not running yet: refused, and the same request can try again.
    let (status, refused) = start("ask-1", None).await;
    assert_eq!(
        (status, &refused["code"]),
        (503, &json!("chat_host_unavailable"))
    );
    board.start_chat_host();

    let (status, first) = start("ask-1", None).await;
    assert_eq!(status, 200, "{first}");
    let run = first["agentRunId"].as_str().unwrap();
    assert_eq!(start("ask-1", None).await, (200, first.clone()));
    let started = |at: usize| chat.starts.lock().unwrap()[at].clone();
    assert_eq!(chat.starts.lock().unwrap().len(), 1, "one chat");
    assert_eq!(
        (
            started(0).agent_run_id.as_str(),
            started(0).provider.as_str()
        ),
        (run, "codex")
    );

    let (status, other) = start("ask-2", Some("claude")).await;
    assert_eq!(status, 200, "{other}");
    assert_ne!(other["agentRunId"], first["agentRunId"]);
    assert_eq!(started(1).provider, "claude");

    // The same request may not mean something else.
    let (status, refused) = start("ask-1", Some("claude")).await;
    assert_eq!(
        (status, &refused["code"]),
        (422, &json!("request_identity_conflict"))
    );
    let (status, refused) = phone
        .post(
            "/runs/start",
            json!({ "requestId": "ask-3", "issueId": "no-such-ticket" }),
        )
        .await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(chat.starts.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_start_carries_the_picked_model_and_the_first_message() {
    let board = RealBoard::open().await;
    board.start_chat_host();
    let phone = board.link.paired().await;
    let ticket = ticket(&phone, &module(&phone, board.folder.path()).await).await;
    let picked = |request: &str, note: &str| {
        phone.post(
            "/runs/start",
            json!({
                "requestId": request,
                "issueId": ticket,
                "choice": { "provider": "claude", "model": "claude-opus-5-5" },
                "note": note,
                "justChat": true,
            }),
        )
    };

    let (status, first) = picked("ask-1", "Only look at the search box.").await;
    assert_eq!(status, 200, "{first}");
    {
        let starts = board.chat.starts.lock().unwrap();
        let [start] = starts.as_slice() else {
            panic!("one chat")
        };
        assert_eq!(start.provider, "claude");
        assert_eq!(start.model.as_deref(), Some("claude-opus-5-5"));
        assert!(start.prompt.contains("Only look at the search box."));
        assert!(!start.prompt.contains("Do this ticket."), "just a chat");
    }

    // A second chat beside the first, which goes on.
    let (status, second) = picked("ask-2", "And the button.").await;
    assert_eq!(status, 200, "{second}");
    assert_ne!(first["agentRunId"], second["agentRunId"]);

    let (status, refused) = picked("ask-3", &"x".repeat(8_001)).await;
    assert_eq!(
        (status, &refused["code"]),
        (422, &json!("launch_note_too_long"))
    );
    assert_eq!(board.chat.starts.lock().unwrap().len(), 2);
}

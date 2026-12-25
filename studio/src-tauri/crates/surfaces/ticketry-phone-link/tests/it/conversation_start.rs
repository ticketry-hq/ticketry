//! A Conversation without a ticket, from a phone: started, listed, read,
//! spoken in, renamed and closed on a real Ticketry board. Only the chat host
//! is a fake.

use serde_json::{json, Value};
use ticketry_launch::{ConversationRead, Delivery, RunConversation};

use super::link_fixture::Phone;
use super::real_board::{field, module, Module, RealBoard};

const CREATE: &str =
    "mutation($input:AgentRunCreateInput!){run:agent_run_create(input:$input){id host scope}}";

fn asked(module: &Module, request: &str, prompt: &str) -> Value {
    json!({"input":{
        "clientRequestId": request, "projectId": module.project, "moduleId": module.id,
        "prompt": prompt,
    }})
}

async fn listed(phone: &Phone<'_>, module: &Module) -> Value {
    let query = "query($p:String!){rows:instant_run_tickets(project_id:$p){agent_run_id module_id title user_title host closed_at}}";
    field(phone, "rows", query, json!({"p": module.project})).await
}

#[tokio::test]
async fn one_request_id_starts_one_conversation_and_the_project_lists_it() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let module = module(&phone, board.folder.path()).await;
    let ask = asked(&module, "ask-1", "Why is the sky blue?");

    // Chat is not running yet: refused, and the same request can try again.
    let refused = phone.graphql(CREATE, ask.clone()).await;
    assert_eq!(
        refused["errors"][0]["extensions"]["code"],
        "chat_host_unavailable"
    );
    board.start_chat_host();

    let first = field(&phone, "run", CREATE, ask.clone()).await;
    let again = field(&phone, "run", CREATE, ask).await;
    assert_eq!(again, first);
    assert_eq!(
        (&first["host"], &first["scope"]),
        (&json!("t3_thread"), &json!("instant"))
    );
    let started: Vec<_> = board
        .chat
        .starts
        .lock()
        .unwrap()
        .iter()
        .map(|start| start.agent_run_id.clone())
        .collect();
    assert_eq!(started, [first["id"].as_str().unwrap()], "one chat");

    let other = field(
        &phone,
        "run",
        CREATE,
        asked(&module, "ask-2", "And at night?"),
    )
    .await;
    assert_ne!(other["id"], first["id"]);
    assert_eq!(
        listed(&phone, &module).await[1],
        json!({
            "agent_run_id": first["id"], "module_id": module.id, "title": "Untitled instant chat",
            "user_title": null, "host": "t3_thread", "closed_at": null,
        })
    );
}

#[tokio::test]
async fn a_conversation_is_read_answered_renamed_and_closed_like_any_other_run() {
    let board = RealBoard::open().await;
    board.start_chat_host();
    let phone = board.link.paired().await;
    let module = module(&phone, board.folder.path()).await;
    let run = field(&phone, "run", CREATE, asked(&module, "ask-1", "Hello")).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    board
        .chat
        .conversations
        .lock()
        .unwrap()
        .push_back(Ok(ConversationRead::Changed(RunConversation {
            sequence: 3,
            working: false,
            entries: Vec::new(),
            truncated: false,
            request: None,
        })));
    board
        .chat
        .deliveries
        .lock()
        .unwrap()
        .push_back(Ok(Delivery::Sent));
    board.chat.answered.lock().unwrap().push_back(Ok(()));

    let (status, conversation) = phone.get(&format!("/runs/{run}/conversation")).await;
    assert_eq!((status, &conversation["sequence"]), (200, &json!(3)));
    let reply = json!({ "requestId": "say-1", "text": "Go on" });
    assert_eq!(
        phone.post(&format!("/runs/{run}/reply"), reply).await,
        (200, json!({ "delivery": "sent" }))
    );
    let answer = json!({
        "requestId": "answer-1", "personRequestId": "question-1",
        "answer": { "decision": "accept" },
    });
    assert_eq!(
        phone.post(&format!("/runs/{run}/answer"), answer).await,
        (200, json!({}))
    );
    assert_eq!(board.chat.replies.lock().unwrap()[0].0, run);
    assert_eq!(board.chat.answers.lock().unwrap()[0].0, run);

    let update = "mutation($id:String!,$input:AgentRunUpdateInput!){run:update_agent_run(id:$id,input:$input){id closedAt}}";
    let rename = json!({"id": run, "input": {"conversationTitle": "Greeting"}});
    field(&phone, "run", update, rename).await;
    assert_eq!(listed(&phone, &module).await[0]["title"], "Greeting");
    let close = json!({"id": run, "input": {"close": true}});
    assert!(field(&phone, "run", update, close).await["closedAt"].is_string());
    assert!(listed(&phone, &module).await[0]["closed_at"].is_string());
}

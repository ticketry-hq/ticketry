//! A Conversation without a ticket, from a phone: started, listed, read,
//! spoken in, renamed and closed on a real Ticketry board. Only the chat host
//! is a fake.

use sea_orm::EntityTrait;
use serde_json::{json, Value};
use ticketry_entities::launch_effect;
use ticketry_launch::{instant_request, ConversationRead, Delivery, RunConversation, RunHostError};
use ticketry_runs::{LaunchOutcome, RunsServices};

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

async fn agents(phone: &Phone<'_>, on: &[&str], default: &str) {
    let update = "mutation($on:[String!]!,$default:String!){saved:update_provider_catalog(activated_providers:$on,codex_profiles:[],default_provider:$default){global_default{provider}}}";
    field(
        phone,
        "saved",
        update,
        json!({"on": on, "default": default}),
    )
    .await;
}

/// The words Settings puts before the first message of every conversation.
async fn instructions(phone: &Phone<'_>, words: &str) {
    let update = "mutation($words:String!){saved:update_instant_launch_setting(initial_prompt:$words,auto_close:false){value}}";
    field(phone, "saved", update, json!({ "words": words })).await;
}

/// The chat gets both; what the person reads is their own request, also after
/// the instructions were changed.
#[tokio::test]
async fn a_conversations_own_words_stay_apart_from_the_instructions_sent_before_them() {
    let board = RealBoard::open().await;
    board.start_chat_host();
    let phone = board.link.paired().await;
    let module = module(&phone, board.folder.path()).await;
    instructions(&phone, "Be brief 🦀.").await;
    let words = "Why is the sky blue?\n\nAnd at night?";
    for provider in ["claude", "codex"] {
        let mut ask = asked(&module, provider, words);
        ask["input"]["provider"] = json!(provider);
        field(&phone, "run", CREATE, ask).await;
    }
    instructions(&phone, "Be thorough.").await;

    let started = board.chat.starts.lock().unwrap().clone();
    assert_eq!(started.len(), 2);
    for start in started {
        assert_eq!(start.prompt, format!("Be brief 🦀.\n\n{words}"));
        let launch = launch_effect::Entity::find_by_id(&start.effect_id)
            .one(board.database())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            instant_request(&start.prompt, launch.policy_reference.as_deref()),
            Some(words),
            "{}",
            start.provider
        );
    }
}

/// The answer to the start was lost, and the Mac's settings changed before the
/// phone asked again.
#[tokio::test]
async fn a_repeated_start_returns_the_first_run_whatever_the_settings_say_now() {
    let board = RealBoard::open().await;
    board.start_chat_host();
    let phone = board.link.paired().await;
    let module = module(&phone, board.folder.path()).await;
    instructions(&phone, "Be brief.").await;
    let by_default = asked(&module, "ask-default", "Why is the sky blue?");
    let mut by_codex = asked(&module, "ask-codex", "And at night?");
    by_codex["input"]["provider"] = json!("codex");
    let mut first = Vec::new();
    for ask in [&by_default, &by_codex] {
        first.push(field(&phone, "run", CREATE, ask.clone()).await);
    }

    // Another default, then the agent both started with turned off.
    instructions(&phone, "Be thorough.").await;
    for on in [&["codex", "claude"][..], &["claude"][..]] {
        agents(&phone, on, "claude").await;
        for _ in 0..2 {
            for (ask, first) in [&by_default, &by_codex].into_iter().zip(&first) {
                assert_eq!(&field(&phone, "run", CREATE, ask.clone()).await, first);
            }
        }
    }

    // Other words or another agent are not a repeat, and start nothing either.
    let mut other_agent = by_default.clone();
    other_agent["input"]["provider"] = json!("claude");
    for other in [
        asked(&module, "ask-default", "Why is the sea blue?"),
        other_agent,
    ] {
        let refused = phone.graphql(CREATE, other).await;
        assert_eq!(
            refused["errors"][0]["extensions"]["code"],
            "terminal_launch_conflict"
        );
    }
    let started = board.chat.starts.lock().unwrap();
    assert_eq!(started.len(), 2, "one launch for each request");
    assert!(started.iter().all(|start| start.provider == "codex"));
}

/// A phone that lost the first answer learns from the repeat how that start
/// went: it never started, or it was closed since.
#[tokio::test]
async fn a_repeated_start_tells_a_refused_launch_and_a_closed_chat_from_a_live_one() {
    const OUTCOME: &str = "mutation($input:AgentRunCreateInput!){run:agent_run_create(input:$input){id status endedAt closedAt}}";
    let board = RealBoard::open().await;
    board.start_chat_host();
    let phone = board.link.paired().await;
    let module = module(&phone, board.folder.path()).await;

    let refused_ask = asked(&module, "ask-refused", "Why is the sky blue?");
    let message = "T3 refused the launch.".to_owned();
    let refusal = RunHostError::Rejected {
        message: message.clone(),
    };
    board.chat.started.lock().unwrap().push_back(Err(refusal));
    let refused = phone.graphql(OUTCOME, refused_ask.clone()).await;
    assert_eq!(
        refused["errors"][0]["extensions"]["code"],
        "chat_launch_rejected"
    );
    // The real chat host settles the launch before it answers with a refusal.
    let (effect, lease) = {
        let starts = board.chat.starts.lock().unwrap();
        (starts[0].effect_id.clone(), starts[0].lease_owner.clone())
    };
    let outcome = LaunchOutcome::Failed {
        code: "chat_launch_rejected".into(),
        message,
        retryable: false,
        cleanup_confirmed: true,
    };
    RunsServices::new(board.database().clone())
        .effects()
        .record_outcome(&effect, &lease, outcome)
        .await
        .unwrap();
    let again = field(&phone, "run", OUTCOME, refused_ask).await;
    assert_eq!(again["status"], "failed");
    assert!(again["endedAt"].is_string() && again["closedAt"].is_null());

    let closed_ask = asked(&module, "ask-closed", "And at night?");
    let live = field(&phone, "run", OUTCOME, closed_ask.clone()).await;
    assert_eq!(live["status"], "running");
    assert!(live["endedAt"].is_null() && live["closedAt"].is_null());
    let close = "mutation($id:String!){run:update_agent_run(id:$id,input:{close:true}){id}}";
    field(&phone, "run", close, json!({"id": live["id"]})).await;
    let again = field(&phone, "run", OUTCOME, closed_ask).await;
    assert_eq!(again["id"], live["id"]);
    assert_eq!(again["status"], "terminated");
    assert!(again["endedAt"].is_string() && again["closedAt"].is_string());
    assert_eq!(
        board.chat.starts.lock().unwrap().len(),
        2,
        "no repeat starts one"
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

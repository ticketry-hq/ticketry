//! Starting an agent, reading its chat, and speaking in it.
//!
//! Every write carries the phone's own request id, namespaced so it can
//! never meet a key Ticketry or another Mac made. Sending the same one again
//! answers from the first.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use ticketry_agent_execution::{launch_run_item, RunItemRequest};
use ticketry_launch::{ConversationRead, Delivery, PersonAnswer, RunHost};
use ticketry_runs::RunHostKind;
use ticketry_settings::LaunchChoice;
use ticketry_work_management::LaunchPick;

use crate::{
    refusal::Refusal,
    routes::{body, to_its_end, LinkState},
    run_refusals::{chat_host_unavailable, host_refused, start_refused},
};

const MAX_ID: usize = 200;
/// The chat host's own request ids nest the ids of what they came from; a
/// Codex question's runs past 300 characters.
const MAX_CHAT_REQUEST_ID: usize = 4_000;
/// Enough for a long paste, small enough to be a message.
const MAX_WORDS: usize = 50_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartBody {
    request_id: String,
    issue_id: String,
    provider: Option<String>,
    /// The model and effort picked for this run alone.
    choice: Option<LaunchChoice>,
    /// What the person adds for the agent.
    note: Option<String>,
    /// Talk about the ticket without the stage's own instructions.
    #[serde(default)]
    just_chat: bool,
}

pub(crate) async fn start(
    State(link): State<LinkState>,
    request: String,
) -> Result<Json<Value>, Refusal> {
    let request: StartBody = body(&request)?;
    let key = request_key(&request.request_id)?;
    checked_id(&request.issue_id, "ticket")?;
    let launch = RunItemRequest {
        issue_id: request.issue_id,
        host: Some(RunHostKind::T3Thread),
        chat_environment_id: None,
        provider: request.provider,
        request_identity: Some(key),
        pick: LaunchPick {
            choice: request.choice,
            note: request.note,
            just_chat: request.just_chat,
            ..Default::default()
        },
        ..Default::default()
    };
    let run = to_its_end(async move {
        let host = &link.shared.host;
        launch_run_item(&host.database, &host.terminal_launch, &host.cleanup, launch)
            .await
            .map_err(start_refused)
    })
    .await?;
    Ok(Json(json!({ "agentRunId": run.agent_run_id })))
}

#[derive(Deserialize)]
pub(crate) struct ConversationQuery {
    after: Option<i64>,
}

pub(crate) async fn conversation(
    State(link): State<LinkState>,
    Path(run_id): Path<String>,
    Query(query): Query<ConversationQuery>,
) -> Result<Json<Value>, Refusal> {
    checked_id(&run_id, "agent")?;
    let read = chat_host(&link)?
        .conversation(&run_id, query.after)
        .await
        .map_err(host_refused)?;
    match read {
        ConversationRead::Unchanged => Ok(Json(json!({ "unchanged": true }))),
        ConversationRead::Changed(conversation) => serde_json::to_value(conversation)
            .map(Json)
            .map_err(|error| Refusal::refused("conversation_unreadable", error.to_string())),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyBody {
    request_id: String,
    text: String,
}

pub(crate) async fn reply(
    State(link): State<LinkState>,
    Path(run_id): Path<String>,
    request: String,
) -> Result<Json<Value>, Refusal> {
    let request: ReplyBody = body(&request)?;
    let key = request_key(&request.request_id)?;
    checked_id(&run_id, "agent")?;
    checked_words(&request.text)?;
    let host = chat_host(&link)?;
    let delivery = to_its_end(async move {
        host.reply(&run_id, &request.text, &key)
            .await
            .map_err(host_refused)
    })
    .await?;
    let delivery = match delivery {
        Delivery::Sent => "sent",
        Delivery::InFlight => "inFlight",
        Delivery::Rejected => "rejected",
    };
    Ok(Json(json!({ "delivery": delivery })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerBody {
    request_id: String,
    person_request_id: String,
    answer: PersonAnswer,
}

pub(crate) async fn answer(
    State(link): State<LinkState>,
    Path(run_id): Path<String>,
    request: String,
) -> Result<Json<Value>, Refusal> {
    let request: AnswerBody = body(&request)?;
    let key = request_key(&request.request_id)?;
    checked_id(&run_id, "agent")?;
    checked_length(&request.person_request_id, "question", MAX_CHAT_REQUEST_ID)?;
    if let PersonAnswer::Answers(answers) = &request.answer {
        if answers.is_empty() {
            return Err(Refusal::invalid_request("The answer is empty."));
        }
        for words in answers.values() {
            checked_words(words)?;
        }
    }
    let host = chat_host(&link)?;
    to_its_end(async move {
        host.answer(&run_id, &request.person_request_id, request.answer, &key)
            .await
            .map_err(host_refused)
    })
    .await?;
    Ok(Json(json!({})))
}

fn chat_host(link: &LinkState) -> Result<Arc<dyn RunHost>, Refusal> {
    link.shared
        .host
        .terminal_launch
        .chat_host()
        .host()
        .ok_or_else(chat_host_unavailable)
}

fn request_key(request_id: &str) -> Result<String, Refusal> {
    checked_id(request_id, "request")?;
    Ok(format!("phone:{request_id}"))
}

fn checked_id(id: &str, what: &str) -> Result<(), Refusal> {
    checked_length(id, what, MAX_ID)
}

fn checked_length(id: &str, what: &str, most: usize) -> Result<(), Refusal> {
    if id.trim().is_empty() || id.len() > most || id.chars().any(char::is_control) {
        return Err(Refusal::invalid_request(format!(
            "The {what} id is not valid."
        )));
    }
    Ok(())
}

fn checked_words(words: &str) -> Result<(), Refusal> {
    if words.trim().is_empty() {
        return Err(Refusal::invalid_request("There is nothing to send."));
    }
    if words.len() > MAX_WORDS {
        return Err(Refusal::refused("too_long", "That is too long to send."));
    }
    Ok(())
}

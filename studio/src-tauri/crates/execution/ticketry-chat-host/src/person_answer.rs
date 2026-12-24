//! A person's answer to one named request of a live chat run.
//!
//! The request is looked up by id in a fresh snapshot, so a late answer can
//! never reach a newer request. The command id comes from the caller's key:
//! T3 keeps a receipt per command id, so sending the same answer again gets
//! the first one's outcome and answers nothing twice. That receipt also tells
//! a repeat of the answer that closed the request (fine) from an answer to a
//! request someone else closed (refused).

use std::collections::BTreeMap;

use serde_json::{json, Value};
use ticketry_launch::{PersonAnswer, PersonRequest, PersonRequestKind, RunHostError};

use crate::command_journal::digest;
use crate::conversation_snapshot::{read_chat, ChatProjection};
use crate::follow_up_delivery::refused;
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::{OrchestrationCommand, DISPATCH_COMMAND};
use crate::person_request::{decision_word, person_request};
use crate::rpc_connection::RpcError;
use crate::run_threads::has_ended;
use crate::thread_snapshot::{RequestStatus, RuntimeRequest};

impl ChatRunHost {
    pub(crate) async fn answer_request(
        &self,
        agent_run_id: &str,
        request_id: &str,
        answer: PersonAnswer,
        key: &str,
    ) -> Result<(), RunHostError> {
        let endpoint = self.checked_endpoint().await?;
        let thread_id = self.thread_on(&endpoint, agent_run_id).await?;
        if has_ended(&self.database, agent_run_id)
            .await
            .map_err(storage)?
        {
            return Err(closed());
        }
        let chat = read_chat(&endpoint, &thread_id).await?.projection;
        let request = find(&chat, request_id).ok_or_else(closed)?;
        let asked = person_request(&chat, request);
        let waiting = match request.status {
            RequestStatus::Pending if asked.answerable => true,
            // Perhaps by this very answer, whose reply was lost.
            RequestStatus::Resolved => false,
            _ => return Err(closed()),
        };
        let command_id = format!(
            "ticketry-answer-{}",
            digest(&[agent_run_id, request_id, key])
        );
        let command = respond(
            &command_id,
            &thread_id,
            request_id,
            response(&asked, answer)?,
        );
        let connection = self
            .access
            .open_connection(&endpoint)
            .await
            .map_err(|_| RunHostError::Unavailable)?;
        match connection.call(command.tag, command.payload).await {
            Ok(_) => Ok(()),
            Err(RpcError::Rejected { .. }) if !waiting => Err(closed()),
            Err(RpcError::Rejected { message, .. }) => {
                // Closed between the read and the answer, or refused for a
                // reason of T3's own.
                let chat = read_chat(&endpoint, &thread_id).await?.projection;
                match find(&chat, request_id) {
                    Some(request) if request.status == RequestStatus::Pending => {
                        Err(refused(&message))
                    }
                    _ => Err(closed()),
                }
            }
            Err(_) => Err(pending("the answer was sent, but its reply was lost")),
        }
    }
}

/// `request_closed` is the stable word the phone link looks for.
fn closed() -> RunHostError {
    refused("request_closed: this request is no longer waiting for an answer.")
}

fn find<'a>(chat: &'a ChatProjection, request_id: &str) -> Option<&'a RuntimeRequest> {
    chat.runtime_requests
        .iter()
        .find(|request| request.id == request_id)
}

/// The part of the command that answers `asked`.
fn response(
    asked: &PersonRequest,
    answer: PersonAnswer,
) -> Result<(&'static str, Value), RunHostError> {
    match (asked.kind, answer) {
        (PersonRequestKind::Question, PersonAnswer::Answers(answers)) => {
            Ok(("answers", question_answers(asked, answers)?))
        }
        (PersonRequestKind::Permission, PersonAnswer::Decision(decision)) => {
            if !asked.decisions.contains(&decision) {
                return Err(refused("This request does not take that decision."));
            }
            Ok(("decision", json!(decision_word(decision))))
        }
        (PersonRequestKind::Question, _) => Err(refused("A question needs an answer.")),
        (PersonRequestKind::Permission, _) => Err(refused("A permission needs a yes or no.")),
    }
}

/// The answers keyed as T3 takes them, which is by its own question id for
/// either provider: for Codex a short name, for Claude the question's text,
/// because T3 hands that text to Claude as the id.
fn question_answers(
    asked: &PersonRequest,
    mut answers: BTreeMap<String, String>,
) -> Result<Value, RunHostError> {
    let mut keyed = serde_json::Map::new();
    for question in &asked.questions {
        let text = answers
            .remove(&question.id)
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| refused("Answer each question before sending."))?;
        keyed.insert(question.id.clone(), json!(text));
    }
    if !answers.is_empty() {
        return Err(refused("An answer names a question that was not asked."));
    }
    Ok(Value::Object(keyed))
}

fn respond(
    command_id: &str,
    thread_id: &str,
    request_id: &str,
    (field, value): (&str, Value),
) -> OrchestrationCommand {
    OrchestrationCommand {
        tag: DISPATCH_COMMAND,
        payload: json!({
            "type": "runtime-request.respond",
            "commandId": command_id,
            "threadId": thread_id,
            "requestId": request_id,
            field: value,
        }),
    }
}

#[cfg(test)]
#[path = "person_answer_tests.rs"]
mod tests;

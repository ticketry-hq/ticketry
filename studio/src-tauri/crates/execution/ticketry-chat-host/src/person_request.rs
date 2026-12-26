//! What a waiting T3 request asks of a person, and whether T3 still takes the
//! answer.

use ticketry_launch::{
    PermissionDecision, PersonQuestion, PersonRequest, PersonRequestKind, QuestionOption,
};

use crate::conversation_entries::one_line;
use crate::conversation_snapshot::{AskedQuestion, ChatProjection, TurnContent};
use crate::lifecycle_mapping::parse;
use crate::thread_snapshot::{RequestStatus, RuntimeRequest};

const DECISIONS: [PermissionDecision; 3] = [
    PermissionDecision::Accept,
    PermissionDecision::AcceptForSession,
    PermissionDecision::Decline,
];

/// T3's word for a decision.
pub(crate) fn decision_word(decision: PermissionDecision) -> &'static str {
    match decision {
        PermissionDecision::Accept => "accept",
        PermissionDecision::AcceptForSession => "acceptForSession",
        PermissionDecision::Decline => "decline",
    }
}

/// The oldest request still waiting in the chat.
pub(crate) fn waiting_request(chat: &ChatProjection) -> Option<PersonRequest> {
    chat.runtime_requests
        .iter()
        .filter(|request| request.status == RequestStatus::Pending)
        .min_by_key(|request| request.created_at.as_deref().and_then(parse))
        .map(|request| person_request(chat, request))
}

/// `request` as a person sees it.
pub(crate) fn person_request(chat: &ChatProjection, request: &RuntimeRequest) -> PersonRequest {
    let (kind, prompt, questions, decisions) = if request.kind == "user_input" {
        let questions = chat.questions(&request.id);
        let heading = questions
            .first()
            .and_then(|question| question.header.as_deref())
            .map_or_else(|| "Question".to_owned(), one_line);
        let questions = questions.iter().map(person_question).collect::<Vec<_>>();
        (PersonRequestKind::Question, heading, questions, Vec::new())
    } else {
        let (prompt, decisions) = permission(chat, request);
        (PersonRequestKind::Permission, prompt, Vec::new(), decisions)
    };
    PersonRequest {
        id: request.id.clone(),
        kind,
        answerable: takes_answers(request) && !(questions.is_empty() && decisions.is_empty()),
        prompt,
        questions,
        decisions,
        created_at: request.created_at.clone(),
    }
}

/// Whether T3 still takes an answer: from the live agent, or as a message for
/// a question that outlived its agent's session (T3 restarted meanwhile).
fn takes_answers(request: &RuntimeRequest) -> bool {
    let capability = request
        .response_capability
        .as_ref()
        .and_then(|capability| capability["type"].as_str());
    matches!(capability, Some("live" | "message"))
}

fn person_question(question: &AskedQuestion) -> PersonQuestion {
    PersonQuestion {
        id: question.id.clone(),
        header: question.header.clone(),
        question: question.question.clone(),
        multi_select: question.multi_select,
        options: question
            .options
            .iter()
            .map(|option| QuestionOption {
                label: option.label.clone(),
                // Claude's options repeat the label when they have no more
                // to say.
                description: option
                    .description
                    .clone()
                    .filter(|description| *description != option.label),
            })
            .collect(),
    }
}

/// What a permission request wants to do, and the decisions it takes. A kind
/// this build does not know takes none: it can only be settled on the Mac.
fn permission(
    chat: &ChatProjection,
    request: &RuntimeRequest,
) -> (String, Vec<PermissionDecision>) {
    if !request.asks_permission() {
        return ("The agent is waiting on your Mac".to_owned(), Vec::new());
    }
    let asked = chat.turn_items.iter().find_map(|item| match &item.content {
        TurnContent::ApprovalRequest {
            request_id,
            prompt,
            reason,
            options,
        } if *request_id == request.id => Some((prompt.as_ref().or(reason.as_ref()), options)),
        _ => None,
    });
    let what = match request.kind.as_str() {
        "command" => "Run a command",
        "file-change" => "Change a file",
        "file-read" => "Read a file",
        _ => "Use a tool",
    };
    let prompt = asked
        .and_then(|(prompt, _)| prompt)
        .filter(|prompt| !prompt.trim().is_empty())
        .map_or_else(|| what.to_owned(), Clone::clone);
    let offered = asked
        .map(|(_, options)| options)
        .filter(|options| !options.is_empty());
    let decisions = DECISIONS
        .into_iter()
        .filter(|decision| {
            offered.is_none_or(|options| {
                options
                    .iter()
                    .any(|option| option.decision == decision_word(*decision))
            })
        })
        .collect();
    (prompt, decisions)
}

#[cfg(test)]
#[path = "person_request_tests.rs"]
mod tests;

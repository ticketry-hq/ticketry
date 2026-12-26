//! Reading a run's chat for a person: its lines, what it waits for, and
//! whether the agent is taking a turn. A run that ended is read the same way
//! for as long as T3 keeps its thread.

use std::collections::HashSet;
use std::time::Duration;

use sea_orm::EntityTrait;
use ticketry_entities::agent_run;
use ticketry_launch::{
    ConversationEntry, ConversationEntryKind, ConversationEntryStatus, ConversationRead,
    RunConversation, RunHostError,
};

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::conversation_entries::{entry_of, message_text};
use crate::conversation_snapshot::{
    read_chat, ChatProjection, ChatSnapshot, TurnContent, TurnItem,
};
use crate::first_message::{first_message_of, FirstMessage};
use crate::launch_send::storage;
use crate::launch_service::ChatRunHost;
use crate::person_request::waiting_request;
use crate::run_threads::{thread_for_run, RunThread};
use crate::thread_snapshot::RunStatus;

/// The most lines one read answers with.
const MOST_ENTRIES: usize = 200;
/// How long the sidecar stays up for the next read of an open chat.
const NEXT_READ: Duration = Duration::from_secs(20);
const ANSWER_MESSAGE: &str = "async-answer:";

impl ChatRunHost {
    /// The chat of `agent_run_id`, or `Unchanged` when the caller already
    /// holds everything up to `after`.
    pub(crate) async fn read_conversation(
        &self,
        agent_run_id: &str,
        after: Option<i64>,
    ) -> Result<ConversationRead, RunHostError> {
        let endpoint = self.checked_endpoint().await?;
        endpoint.need_for(NEXT_READ);
        let thread_id = self.thread_on(&endpoint, agent_run_id).await?;
        let chat = read_chat(&endpoint, &thread_id).await?;
        if after.is_some_and(|after| after >= chat.sequence) {
            return Ok(ConversationRead::Unchanged);
        }
        let run = agent_run::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?;
        let first = match &run {
            Some(run) => first_message_of(&self.database, run)
                .await
                .map_err(storage)?,
            None => FirstMessage::Generated,
        };
        let mut conversation = conversation_from(&chat, &first);
        // T3 may keep a request open that nobody waits for any more: the run
        // ended while it asked, and no answer is taken for it now.
        if run.is_none_or(|run| run.ended_at.is_some()) {
            conversation.request = None;
            conversation.working = false;
        }
        Ok(ConversationRead::Changed(conversation))
    }

    /// The thread of a chat run of this endpoint's environment, ended or not.
    pub(crate) async fn thread_on(
        &self,
        endpoint: &SupervisedEndpoint,
        agent_run_id: &str,
    ) -> Result<String, RunHostError> {
        match thread_for_run(&self.database, endpoint.environment_id(), agent_run_id)
            .await
            .map_err(storage)?
        {
            RunThread::Thread(thread_id) => Ok(thread_id),
            RunThread::NoThread => Err(RunHostError::Unsupported),
            RunThread::OtherEnvironment => Err(RunHostError::Unavailable),
        }
    }
}

fn conversation_from(chat: &ChatSnapshot, first: &FirstMessage) -> RunConversation {
    let projection = &chat.projection;
    let mut entries = entries_of(projection, first);
    let left_out = entries.len().saturating_sub(MOST_ENTRIES);
    entries.drain(..left_out);
    RunConversation {
        sequence: chat.sequence,
        // A queued turn waits behind the one being taken.
        working: projection
            .runs
            .iter()
            .any(|run| !run.status.is_final() && run.status != RunStatus::Queued),
        entries,
        truncated: left_out > 0,
        request: waiting_request(projection),
    }
}

fn entries_of(projection: &ChatProjection, first: &FirstMessage) -> Vec<ConversationEntry> {
    let mut items: Vec<&TurnItem> = projection.turn_items.iter().collect();
    items.sort_by_key(|item| item.ordinal);
    let started_by = items
        .iter()
        .find(|item| matches!(item.content, TurnContent::UserMessage { .. }))
        .map(|item| item.id.as_str());
    // A stop is two items, the request and its outcome; one line is enough
    // once the outcome is there.
    let settled_stops: HashSet<&str> = items
        .iter()
        .filter(|item| matches!(item.content, TurnContent::RunInterruptResult {}))
        .filter_map(|item| item.parent_item_id.as_deref())
        .collect();
    let delivered: HashSet<&str> = items.iter().filter_map(|item| answer_in(item)).collect();
    let mut entries: Vec<ConversationEntry> = items
        .iter()
        .filter(|item| match &item.content {
            TurnContent::RunInterruptRequest {} => !settled_stops.contains(item.id.as_str()),
            TurnContent::UserInputRequest { request_id, .. } => {
                !delivered.contains(request_id.as_str())
            }
            _ => true,
        })
        .filter_map(|item| {
            delivered_answer(item, &items).or_else(|| {
                let starts = started_by == Some(item.id.as_str());
                entry_of(item, starts.then_some(first))
            })
        })
        .collect();
    without_repeated_failures(&mut entries);
    entries.extend(queued_messages(projection, &items));
    entries
}

/// Claude also says why it failed as its own last words. The failure stays.
fn without_repeated_failures(entries: &mut Vec<ConversationEntry>) {
    let repeated: Vec<usize> = (1..entries.len())
        .filter(|&at| {
            let (said, failed) = (&entries[at - 1], &entries[at]);
            said.kind == ConversationEntryKind::Agent
                && failed.kind == ConversationEntryKind::Error
                && said.text.trim() == failed.text.trim()
        })
        .map(|at| at - 1)
        .collect();
    for at in repeated.into_iter().rev() {
        entries.remove(at);
    }
}

/// A question Codex asks without stopping is answered twice in T3: on the
/// request, and in a message T3 writes to hand the answer over, named after
/// the request. This is that request's id.
fn answer_in(item: &TurnItem) -> Option<&str> {
    match &item.content {
        TurnContent::UserMessage { message_id, .. } => message_id.strip_prefix(ANSWER_MESSAGE),
        _ => None,
    }
}

/// The person's answer as its one line, where the agent got it.
fn delivered_answer(item: &TurnItem, items: &[&TurnItem]) -> Option<ConversationEntry> {
    let answered = answer_in(item)?;
    let request = items.iter().find(|item| {
        matches!(&item.content, TurnContent::UserInputRequest { request_id, .. } if request_id == answered)
    })?;
    Some(ConversationEntry {
        id: item.id.clone(),
        at: item.started_at.clone(),
        ..entry_of(request, None)?
    })
}

/// The person's messages that wait behind the current turn. T3 gives them a
/// turn item only once their own turn starts, so without this a reply sent to
/// a busy agent would vanish until then. The id is the one that item will
/// have, so the line stays the same line.
fn queued_messages<'a>(
    projection: &'a ChatProjection,
    items: &[&TurnItem],
) -> impl Iterator<Item = ConversationEntry> + 'a {
    let shown: HashSet<String> = items
        .iter()
        .filter_map(|item| match &item.content {
            TurnContent::UserMessage { message_id, .. } => Some(message_id.clone()),
            _ => None,
        })
        .collect();
    projection
        .runs
        .iter()
        .filter(|run| run.status == RunStatus::Queued)
        .filter_map(|run| run.user_message_id.as_deref())
        .filter(move |id| !shown.contains(*id))
        .filter_map(|id| projection.messages.iter().find(|message| message.id == id))
        .filter(|message| message.created_by.as_deref() == Some("user"))
        // Its request already shows the answer.
        .filter(|message| !message.id.starts_with(ANSWER_MESSAGE))
        .map(|message| ConversationEntry {
            id: format!("turn-item:message:{}", message.id),
            kind: ConversationEntryKind::Person,
            status: ConversationEntryStatus::Running,
            text: message_text(&message.text),
            detail: None,
            at: message.created_at.clone(),
        })
}

#[cfg(test)]
#[path = "conversation_reading_tests.rs"]
mod tests;

//! What a person reads and does inside one run's chat: the values the
//! [`crate::RunHost`] conversation methods answer with.
//!
//! These are host-neutral on purpose. They name no chat host message, id
//! scheme or window type, so a remote reader (Ticketry's phone app) can be
//! served them as they are.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One run's chat at one moment.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunConversation {
    /// Grows whenever anything in the chat changes.
    pub sequence: i64,
    /// True while the agent is taking a turn.
    pub working: bool,
    /// Oldest first, capped to the most recent entries.
    pub entries: Vec<ConversationEntry>,
    /// True when older entries were left out.
    pub truncated: bool,
    /// The oldest request still waiting for a person, if any.
    pub request: Option<PersonRequest>,
}

/// What a caller that already holds one sequence gets back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConversationRead {
    Unchanged,
    Changed(RunConversation),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConversationEntryKind {
    /// A person's message, or the prompt that started the run.
    Person,
    /// The agent's own words.
    Agent,
    /// One thing the agent did: a command, a file change, a tool call.
    Activity,
    /// Something went wrong.
    Error,
    /// A notice from the chat host.
    Notice,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConversationEntryStatus {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationEntry {
    pub id: String,
    pub kind: ConversationEntryKind,
    pub status: ConversationEntryStatus,
    /// The words, or one short line saying what was done.
    pub text: String,
    /// A second line: the changed file's counts, a command's exit code.
    pub detail: Option<String>,
    /// RFC 3339.
    pub at: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PersonRequestKind {
    Question,
    Permission,
}

/// Something the agent cannot continue without.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonRequest {
    pub id: String,
    pub kind: PersonRequestKind,
    /// False once the agent stopped listening: it can be read, not answered.
    pub answerable: bool,
    /// What it wants to do (permission), or a heading.
    pub prompt: String,
    /// Present for a question.
    pub questions: Vec<PersonQuestion>,
    /// Present for a permission request, in the order to show them.
    pub decisions: Vec<PermissionDecision>,
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonQuestion {
    pub id: String,
    pub header: Option<String>,
    pub question: String,
    pub multi_select: bool,
    pub options: Vec<QuestionOption>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub label: String,
    pub description: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionDecision {
    /// Yes, this once.
    Accept,
    /// Yes, and do not ask again in this chat.
    AcceptForSession,
    /// No.
    Decline,
}

/// A person's answer to one [`PersonRequest`].
#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PersonAnswer {
    /// Keyed by [`PersonQuestion::id`]; the host maps them to its own keys.
    Answers(BTreeMap<String, String>),
    Decision(PermissionDecision),
}

//! The parts of a thread's snapshot a person reads: its messages, turn items
//! and open requests, plus the turns they belong to.
//!
//! Same route as [`crate::thread_snapshot`]. A turn item this build cannot
//! read is left out, so a newer T3 never makes the whole chat unreadable.
//! Nothing here logs what the chat says.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Deserializer};
use serde_json::Value;
use ticketry_launch::RunHostError;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::snapshot_request::whole_snapshot;
use crate::thread_snapshot::{says_thread_not_found, RuntimeRequest, SnapshotRun};

/// A long chat's snapshot is megabytes, so it gets longer than the watcher's.
const CHAT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct ChatSnapshot {
    #[serde(rename = "snapshotSequence", default)]
    pub(crate) sequence: i64,
    pub(crate) projection: ChatProjection,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatProjection {
    #[serde(default)]
    pub(crate) runs: Vec<SnapshotRun>,
    #[serde(default)]
    pub(crate) runtime_requests: Vec<RuntimeRequest>,
    #[serde(default)]
    pub(crate) messages: Vec<ChatMessage>,
    #[serde(default, deserialize_with = "readable_items")]
    pub(crate) turn_items: Vec<TurnItem>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatMessage {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) created_by: Option<String>,
    #[serde(default)]
    pub(crate) created_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TurnItem {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) ordinal: i64,
    #[serde(default)]
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(default)]
    pub(crate) started_at: Option<String>,
    #[serde(default)]
    pub(crate) completed_at: Option<String>,
    #[serde(default)]
    pub(crate) parent_item_id: Option<String>,
    #[serde(flatten)]
    pub(crate) content: TurnContent,
}

/// What a turn item is, by T3's `type`.
#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum TurnContent {
    UserMessage {
        message_id: String,
        text: String,
    },
    AssistantMessage {
        text: String,
        #[serde(default)]
        streaming: bool,
    },
    CommandExecution {
        input: String,
        #[serde(default)]
        exit_code: Option<i64>,
    },
    FileChange {
        file_name: String,
        #[serde(default)]
        additions: Option<i64>,
        #[serde(default)]
        deletions: Option<i64>,
    },
    DynamicTool {
        #[serde(default)]
        tool_name: Option<String>,
        #[serde(default)]
        input: Value,
    },
    FileSearch {
        #[serde(default)]
        pattern: Option<String>,
    },
    WebSearch {
        #[serde(default)]
        patterns: Vec<String>,
    },
    Checkpoint {
        #[serde(default)]
        files: Vec<ChangedFile>,
    },
    ApprovalRequest {
        request_id: String,
        #[serde(default)]
        prompt: Option<String>,
        #[serde(default)]
        reason: Option<String>,
        /// The answers this request takes; T3 leaves it out for the usual ones.
        #[serde(default)]
        options: Vec<ApprovalOption>,
    },
    UserInputRequest {
        request_id: String,
        #[serde(default)]
        questions: Vec<AskedQuestion>,
        #[serde(default)]
        question_answer: Option<QuestionAnswer>,
    },
    RunInterruptRequest {},
    RunInterruptResult {},
    SystemNotice {
        message: String,
    },
    Notification {
        #[serde(default)]
        outcome: Option<String>,
        summary: String,
        #[serde(default)]
        detail: Option<String>,
    },
    Error {
        failure: Failure,
    },
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ChangedFile {
    #[serde(default)]
    pub(crate) additions: i64,
    #[serde(default)]
    pub(crate) deletions: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ApprovalOption {
    pub(crate) decision: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AskedQuestion {
    /// The key T3 takes the answer under. For Claude it is the question's
    /// own text, for Codex a short name.
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) header: Option<String>,
    pub(crate) question: String,
    #[serde(default)]
    pub(crate) options: Vec<AskedOption>,
    #[serde(default)]
    pub(crate) multi_select: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct AskedOption {
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) description: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct QuestionAnswer {
    /// By question id: text, or a list for a question that takes several.
    #[serde(default)]
    pub(crate) answers: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Failure {
    pub(crate) message: String,
}

fn readable_items<'de, D: Deserializer<'de>>(items: D) -> Result<Vec<TurnItem>, D::Error> {
    Ok(Vec::<Value>::deserialize(items)?
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect())
}

impl ChatProjection {
    /// The question T3 asked with `request_id`.
    pub(crate) fn questions(&self, request_id: &str) -> &[AskedQuestion] {
        self.turn_items
            .iter()
            .find_map(|item| match &item.content {
                TurnContent::UserInputRequest {
                    request_id: id,
                    questions,
                    ..
                } if id == request_id => Some(questions.as_slice()),
                _ => None,
            })
            .unwrap_or_default()
    }
}

/// Reads `thread_id`'s chat. A thread the host does not have is refused; no
/// answer means the host cannot be reached now.
pub(crate) async fn read_chat(
    endpoint: &SupervisedEndpoint,
    thread_id: &str,
) -> Result<ChatSnapshot, RunHostError> {
    let bearer = endpoint.bearer_token();
    let (status, body) = whole_snapshot(
        endpoint.origin(),
        bearer.expose_for_header(),
        thread_id,
        CHAT_TIMEOUT,
    )
    .await
    .ok_or(RunHostError::Unavailable)?;
    match status {
        200 => serde_json::from_slice(body.as_ref()).map_err(|_| RunHostError::Unavailable),
        404 if says_thread_not_found(body.as_ref()) => Err(RunHostError::Rejected {
            message: "The chat server does not have this chat.".to_owned(),
        }),
        _ => Err(RunHostError::Unavailable),
    }
}

#[cfg(test)]
pub(crate) fn chat_from(value: Value) -> ChatSnapshot {
    serde_json::from_value(value).expect("a chat snapshot")
}

//! One line of a run's chat from one T3 turn item.
//!
//! The agent's reasoning, its requests (shown on their own while they wait)
//! and item types this build does not know give no line. An answered question
//! gives the person's answer.

use serde_json::Value;
use ticketry_launch::{ConversationEntry, ConversationEntryKind, ConversationEntryStatus};

use crate::conversation_snapshot::{AskedQuestion, QuestionAnswer, TurnContent, TurnItem};

/// The longest an activity line or a second line gets.
const LINE_LENGTH: usize = 160;
/// How much of the launch prompt is shown. Ticketry writes that prompt itself
/// and it runs to pages, while a person only needs to recognize it.
const LAUNCH_PROMPT_LENGTH: usize = 600;

/// The line `item` gives, if any. `launch_prompt` marks the message that
/// started the run.
pub(crate) fn entry_of(item: &TurnItem, launch_prompt: bool) -> Option<ConversationEntry> {
    let mut status = status_of(&item.status);
    let (kind, text, detail) = match &item.content {
        TurnContent::UserMessage { text, .. } => {
            let text = if launch_prompt {
                shorten(text.trim(), LAUNCH_PROMPT_LENGTH)
            } else {
                message_text(text)
            };
            (ConversationEntryKind::Person, text, None)
        }
        TurnContent::AssistantMessage { text, streaming } => {
            if text.trim().is_empty() {
                return None;
            }
            if *streaming {
                status = ConversationEntryStatus::Running;
            }
            (ConversationEntryKind::Agent, text.clone(), None)
        }
        TurnContent::CommandExecution { input, exit_code } => {
            let failed = exit_code.filter(|code| *code != 0);
            if failed.is_some() {
                status = ConversationEntryStatus::Failed;
            }
            let text = item
                .title
                .as_deref()
                .map_or_else(|| command_line(input), one_line);
            let detail = failed.map(|code| format!("Exit code {code}"));
            (ConversationEntryKind::Activity, text, detail)
        }
        TurnContent::FileChange {
            file_name,
            additions,
            deletions,
        } => {
            let counts = (additions.is_some() || deletions.is_some())
                .then(|| counts(additions.unwrap_or(0), deletions.unwrap_or(0)));
            let verb = match item.status.as_str() {
                "completed" => "Edited",
                "pending" | "running" | "waiting" => "Editing",
                _ => "Edit of",
            };
            let text = one_line(&format!("{verb} {}", base_name(file_name)));
            (ConversationEntryKind::Activity, text, counts)
        }
        TurnContent::Checkpoint { files } => {
            let text = match files.len() {
                0 => return None,
                1 => "Changed 1 file".to_owned(),
                count => format!("Changed {count} files"),
            };
            let counts = counts(
                files.iter().map(|file| file.additions).sum(),
                files.iter().map(|file| file.deletions).sum(),
            );
            (ConversationEntryKind::Activity, text, Some(counts))
        }
        TurnContent::DynamicTool { tool_name, input } => {
            let name = tool_name.as_deref().or(item.title.as_deref());
            // Claude asks through a tool; the question itself says it.
            if name == Some("AskUserQuestion") {
                return None;
            }
            let (text, detail) = tool_line(name, input);
            (ConversationEntryKind::Activity, text, detail)
        }
        TurnContent::FileSearch { pattern } => (
            ConversationEntryKind::Activity,
            "Searched files".to_owned(),
            pattern.as_deref().map(one_line),
        ),
        TurnContent::WebSearch { patterns } => (
            ConversationEntryKind::Activity,
            "Searched the web".to_owned(),
            patterns.first().map(|pattern| one_line(pattern)),
        ),
        TurnContent::UserInputRequest {
            questions,
            question_answer,
            ..
        } => {
            let (text, detail) = answered(questions, question_answer.as_ref()?)?;
            (ConversationEntryKind::Person, text, detail)
        }
        TurnContent::RunInterruptRequest {} => (
            ConversationEntryKind::Notice,
            "Stop requested".to_owned(),
            None,
        ),
        TurnContent::RunInterruptResult {} => {
            (ConversationEntryKind::Notice, "Stopped".to_owned(), None)
        }
        TurnContent::SystemNotice { message } => match item.title.as_deref() {
            Some(title) => (
                ConversationEntryKind::Notice,
                one_line(title),
                Some(one_line(message)),
            ),
            None => (ConversationEntryKind::Notice, one_line(message), None),
        },
        TurnContent::Notification {
            outcome,
            summary,
            detail,
        } => {
            if outcome.as_deref() == Some("failed") {
                status = ConversationEntryStatus::Failed;
            }
            let detail = detail.as_deref().map(one_line);
            (ConversationEntryKind::Notice, one_line(summary), detail)
        }
        TurnContent::Error { failure } => {
            status = ConversationEntryStatus::Failed;
            let title = item.title.as_deref().map(one_line);
            (ConversationEntryKind::Error, failure.message.clone(), title)
        }
        TurnContent::ApprovalRequest { .. } | TurnContent::Other => return None,
    };
    let stopped = kind == ConversationEntryKind::Activity
        && matches!(item.status.as_str(), "interrupted" | "cancelled");
    Some(ConversationEntry {
        id: item.id.clone(),
        kind,
        status,
        text,
        detail: detail.or_else(|| stopped.then(|| "Stopped".to_owned())),
        at: match &item.content {
            TurnContent::UserInputRequest { .. } => item.completed_at.clone(),
            _ => item.started_at.clone(),
        },
    })
}

fn status_of(status: &str) -> ConversationEntryStatus {
    match status {
        "pending" | "running" | "waiting" => ConversationEntryStatus::Running,
        "failed" => ConversationEntryStatus::Failed,
        _ => ConversationEntryStatus::Done,
    }
}

/// A message can be nothing but attachments, which this chat does not carry.
pub(crate) fn message_text(text: &str) -> String {
    if text.trim().is_empty() {
        "Attachment".to_owned()
    } else {
        text.to_owned()
    }
}

/// What the person answered; with one question, the question is the second
/// line, with several each answer names its question.
fn answered(
    questions: &[AskedQuestion],
    answer: &QuestionAnswer,
) -> Option<(String, Option<String>)> {
    let given: Vec<(&AskedQuestion, String)> = questions
        .iter()
        .filter_map(|question| Some((question, answer_text(answer.answers.get(&question.id)?)?)))
        .collect();
    match given.as_slice() {
        [] => None,
        [(question, text)] => Some((text.clone(), Some(one_line(&question.question)))),
        several => Some((
            several
                .iter()
                .map(|(question, text)| format!("{}: {text}", one_line(&question.question)))
                .collect::<Vec<_>>()
                .join("\n"),
            None,
        )),
    }
}

fn answer_text(answer: &Value) -> Option<String> {
    let text = match answer {
        Value::String(text) => text.clone(),
        Value::Array(several) => several
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// The command's first line, without the login shell Codex wraps it in
/// (`/bin/zsh -lc '…'`).
fn command_line(input: &str) -> String {
    let command = input.trim();
    let wrapped = [
        "/bin/zsh -lc ",
        "/bin/bash -lc ",
        "/bin/sh -lc ",
        "bash -lc ",
    ]
    .iter()
    .find_map(|shell| command.strip_prefix(shell));
    let Some(quoted) = wrapped else {
        return one_line(command);
    };
    for quote in ['\'', '"'] {
        if let Some(inner) = quoted
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return one_line(&inner.replace("\\\"", "\""));
        }
    }
    one_line(quoted)
}

/// `Read notes.md` for a tool that names a file, else `Used <tool>` with what
/// it looked for.
fn tool_line(name: Option<&str>, input: &Value) -> (String, Option<String>) {
    let Some(name) = name else {
        return ("Used a tool".to_owned(), None);
    };
    let text_of = |keys: &[&str]| keys.iter().find_map(|key| input[*key].as_str());
    if let Some(path) = text_of(&["file_path", "path"]) {
        return (one_line(&format!("{name} {}", base_name(path))), None);
    }
    // Claude spells an MCP tool `mcp__server__tool`; Codex, `server.tool`.
    let name = name
        .strip_prefix("mcp__")
        .map_or_else(|| name.to_owned(), |rest| rest.replacen("__", ".", 1));
    let detail = text_of(&["description", "query", "pattern", "url"]).map(one_line);
    (one_line(&format!("Used {name}")), detail)
}

fn base_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

fn counts(additions: i64, deletions: i64) -> String {
    format!("+{additions} -{deletions}")
}

/// The first line that says something, at most [`LINE_LENGTH`] long.
pub(crate) fn one_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    shorten(line.unwrap_or_default(), LINE_LENGTH)
}

fn shorten(text: &str, length: usize) -> String {
    match text.char_indices().nth(length) {
        Some((end, _)) => format!("{}\u{2026}", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

#[cfg(test)]
#[path = "conversation_entries_tests.rs"]
mod tests;

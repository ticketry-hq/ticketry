use serde_json::json;
use ticketry_launch::{ConversationEntryKind as Kind, ConversationEntryStatus as Status};

use super::*;

fn item(value: Value) -> TurnItem {
    let mut whole = json!({"id": "item-1", "ordinal": 1, "status": "completed", "title": null,
                           "startedAt": "2026-12-07T10:00:00.000Z",
                           "completedAt": "2026-12-07T10:00:09.000Z"});
    for (key, field) in value.as_object().unwrap() {
        whole[key] = field.clone();
    }
    serde_json::from_value(whole).unwrap()
}

/// The line as `(kind, status, text, detail)`.
fn line(value: Value) -> Option<(Kind, Status, String, Option<String>)> {
    entry_of(&item(value), false).map(|entry| (entry.kind, entry.status, entry.text, entry.detail))
}

fn shown(
    kind: Kind,
    status: Status,
    text: &str,
    detail: Option<&str>,
) -> Option<(Kind, Status, String, Option<String>)> {
    Some((kind, status, text.to_owned(), detail.map(str::to_owned)))
}

#[test]
fn a_persons_message_is_whole_and_only_the_launch_prompt_is_cut() {
    let long = "word ".repeat(400);
    let message = json!({"type": "user_message", "messageId": "m", "text": long});
    let entry = entry_of(&item(message.clone()), false).unwrap();
    assert_eq!((entry.kind, entry.status), (Kind::Person, Status::Done));
    assert_eq!(entry.text, long);
    assert_eq!(entry.at.as_deref(), Some("2026-12-07T10:00:00.000Z"));
    let prompt = entry_of(&item(message), true).unwrap().text;
    assert!(prompt.ends_with("word\u{2026}"), "{prompt}");
    assert!(prompt.chars().count() <= LAUNCH_PROMPT_LENGTH + 1);
    let attached = json!({"type": "user_message", "messageId": "m", "text": ""});
    assert_eq!(
        line(attached),
        shown(Kind::Person, Status::Done, "Attachment", None)
    );
}

#[test]
fn the_agents_words_run_while_they_stream() {
    let words = |text: &str, streaming: bool| {
        json!({"type": "assistant_message", "messageId": "m", "text": text,
               "streaming": streaming, "phase": "final_answer"})
    };
    assert_eq!(
        line(words("Two\nlines", true)),
        shown(Kind::Agent, Status::Running, "Two\nlines", None)
    );
    assert_eq!(
        line(words("Done.", false)),
        shown(Kind::Agent, Status::Done, "Done.", None)
    );
    assert_eq!(line(words("", true)), None, "nothing said yet");
    assert_eq!(
        line(json!({"type": "reasoning", "text": "Hmm", "streaming": false})),
        None
    );
}

#[test]
fn a_command_is_its_first_line_and_says_how_it_failed() {
    let command = |input: &str, status: &str, exit: Value| json!({"type": "command_execution", "input": input, "status": status, "exitCode": exit});
    assert_eq!(
        line(command("bun test\necho done", "running", Value::Null)),
        shown(Kind::Activity, Status::Running, "bun test", None)
    );
    assert_eq!(
        line(command(
            "/bin/zsh -lc \"printf \\\"hi\\\" > a.txt\"",
            "completed",
            json!(0)
        )),
        shown(Kind::Activity, Status::Done, "printf \"hi\" > a.txt", None)
    );
    assert_eq!(
        line(command("/bin/zsh -lc 'pwd -P'", "completed", json!(2))),
        shown(
            Kind::Activity,
            Status::Failed,
            "pwd -P",
            Some("Exit code 2")
        )
    );
    assert_eq!(
        line(command("sleep 60", "interrupted", Value::Null)),
        shown(Kind::Activity, Status::Done, "sleep 60", Some("Stopped"))
    );
    let mut prepared = command("Preparing workspace", "completed", json!(0));
    prepared["title"] = json!("Workspace ready");
    assert_eq!(
        line(prepared),
        shown(Kind::Activity, Status::Done, "Workspace ready", None)
    );
    let long = line(command(&"x".repeat(500), "completed", json!(0)))
        .unwrap()
        .2;
    assert_eq!(long.chars().count(), LINE_LENGTH + 1);
}

#[test]
fn file_changes_name_the_file_and_count_lines_when_t3_does() {
    let edit = json!({"type": "file_change", "fileName": "/w/src/ModulePicker.tsx",
                      "additions": 84, "deletions": 12});
    assert_eq!(
        line(edit),
        shown(
            Kind::Activity,
            Status::Done,
            "Edited ModulePicker.tsx",
            Some("+84 -12")
        )
    );
    assert_eq!(
        line(json!({"type": "file_change", "fileName": "notes.md"})),
        shown(Kind::Activity, Status::Done, "Edited notes.md", None)
    );
    let unfinished = |status: &str| {
        line(json!({"type": "file_change", "fileName": "notes.md", "status": status})).unwrap()
    };
    assert_eq!(unfinished("running").2, "Editing notes.md");
    let declined = unfinished("cancelled");
    assert_eq!(
        (declined.2.as_str(), declined.3.as_deref()),
        ("Edit of notes.md", Some("Stopped"))
    );
    let turn = json!({"type": "checkpoint", "files": [
        {"path": "a", "kind": "modified", "additions": 3, "deletions": 1},
        {"path": "b", "kind": "added", "additions": 4, "deletions": 0}]});
    assert_eq!(
        line(turn),
        shown(
            Kind::Activity,
            Status::Done,
            "Changed 2 files",
            Some("+7 -1")
        )
    );
    assert_eq!(line(json!({"type": "checkpoint", "files": []})), None);
}

#[test]
fn tools_are_named_as_a_person_would() {
    let tool = |name: &str, input: Value| json!({"type": "dynamic_tool", "toolName": name, "input": input});
    let done = |text: &str, detail| shown(Kind::Activity, Status::Done, text, detail);
    assert_eq!(
        line(tool("Read", json!({"file_path": "/w/notes.md"}))),
        done("Read notes.md", None)
    );
    assert_eq!(
        line(tool("Grep", json!({"pattern": "fn main"}))),
        done("Used Grep", Some("fn main"))
    );
    assert_eq!(
        line(tool("mcp__ticketry__get_item", json!({}))),
        done("Used ticketry.get_item", None)
    );
    assert_eq!(
        line(tool("ticketry.whoami", json!({}))),
        done("Used ticketry.whoami", None)
    );
    assert_eq!(
        line(tool("AskUserQuestion", json!({"questions": []}))),
        None,
        "the question is shown on its own"
    );
    assert_eq!(
        line(json!({"type": "web_search", "patterns": ["tauri ios"]})),
        done("Searched the web", Some("tauri ios"))
    );
    assert_eq!(
        line(json!({"type": "file_search"})),
        done("Searched files", None)
    );
}

#[test]
fn an_answered_question_is_the_persons_answer_and_requests_are_no_line() {
    let question =
        |id: &str, text: &str| json!({"id": id, "header": "H", "question": text, "options": []});
    let mut asked = json!({"type": "user_input_request", "requestId": "r",
                           "questions": [question("greeting", "Hello or goodbye?")]});
    assert_eq!(line(asked.clone()), None, "still waiting");
    asked["questionAnswer"] = json!({"requestId": "r", "answers": {"greeting": "Hello"}});
    let entry = entry_of(&item(asked.clone()), false).unwrap();
    assert_eq!((entry.kind, entry.text.as_str()), (Kind::Person, "Hello"));
    assert_eq!(entry.detail.as_deref(), Some("Hello or goodbye?"));
    assert_eq!(
        entry.at.as_deref(),
        Some("2026-12-07T10:00:09.000Z"),
        "when it was answered"
    );
    asked["questions"] = json!([question("a", "One?"), question("b", "Which?")]);
    asked["questionAnswer"]["answers"] = json!({"a": "Yes", "b": ["X", "Y"]});
    assert_eq!(
        line(asked),
        shown(Kind::Person, Status::Done, "One?: Yes\nWhich?: X, Y", None)
    );
    let approval = json!({"type": "approval_request", "requestId": "r", "requestKind": "command",
                          "prompt": "rm x"});
    assert_eq!(line(approval), None);
}

#[test]
fn notices_and_errors_say_what_happened() {
    let mut notice = json!({"type": "system_notice", "message": "It did not answer."});
    assert_eq!(
        line(notice.clone()),
        shown(Kind::Notice, Status::Done, "It did not answer.", None)
    );
    notice["title"] = json!("A server failed to start");
    assert_eq!(
        line(notice),
        shown(
            Kind::Notice,
            Status::Done,
            "A server failed to start",
            Some("It did not answer.")
        )
    );
    let told = json!({"type": "notification", "source": {"kind": "command"}, "outcome": "failed",
                      "summary": "The build stopped", "detail": "Line one\nLine two"});
    assert_eq!(
        line(told),
        shown(
            Kind::Notice,
            Status::Failed,
            "The build stopped",
            Some("Line one")
        )
    );
    assert_eq!(
        line(json!({"type": "run_interrupt_request", "message": "ticketry_cleanup"})),
        shown(Kind::Notice, Status::Done, "Stop requested", None)
    );
    assert_eq!(
        line(json!({"type": "run_interrupt_result", "status": "interrupted", "message": "x"})),
        shown(Kind::Notice, Status::Done, "Stopped", None)
    );
    let error = json!({"type": "error", "status": "failed", "title": "Provider error",
                       "failure": {"class": "provider_error", "message": "Out of credit.", "code": null}});
    assert_eq!(
        line(error),
        shown(
            Kind::Error,
            Status::Failed,
            "Out of credit.",
            Some("Provider error")
        )
    );
    assert_eq!(line(json!({"type": "something_new", "text": "?"})), None);
}

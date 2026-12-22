//! `delegate_to_subtask` end to end (CDN-4087): the pinned T3 runs a ticket
//! Chat whose provider is a scripted Codex. During the parent's turn that
//! provider calls the tool through the run server T3 configured for it, so
//! the credential, `ticketry-hook`, the MCP socket, the chat host and T3's
//! delegation are all the product's own. Only the model is scripted.
//!
//! `TICKETRY_SCRIPTED_CODEX` names the script's folder: it writes `trace`
//! there and acts on `<encoded thread id>.tool` and `.finish`. With
//! `TICKETRY_DELEGATION_HOLD=<file>` the case writes the two runs' threads to
//! that file while both chats are live and waits until it is removed, so the
//! desktop chat check can open them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use super::fixture::{self, TICKETS};
use super::harness::{Harness, LiveSettings};
use super::{launch_chat, report, run_statuses};

const HOLD_LIMIT: Duration = Duration::from_secs(1200);

struct ScriptedCodex(PathBuf);

impl ScriptedCodex {
    fn from_environment() -> Self {
        let folder = std::env::var("TICKETRY_SCRIPTED_CODEX")
            .expect("TICKETRY_SCRIPTED_CODEX must name the scripted provider's folder");
        assert!(folder.contains("/scratchpad/"), "{folder} is not scratch");
        Self(folder.into())
    }

    fn trace(&self) -> Vec<Value> {
        let lines = std::fs::read_to_string(self.0.join("trace")).unwrap_or_default();
        let rows: Vec<Value> = lines
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        if let Some(failed) = rows.iter().find(|row| row.get("error").is_some()) {
            panic!("the scripted provider failed: {}", failed["error"]);
        }
        rows
    }

    /// The first traced row that `matches`, within a minute.
    async fn wait(&self, what: &str, matches: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..240 {
            if let Some(row) = self.trace().into_iter().find(|row| matches(row)) {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        panic!("the scripted provider never showed {what}");
    }

    fn signal(&self, thread: &str, kind: &str, content: &str) {
        let name = thread.replace('%', "%25").replace(':', "%3A");
        let draft = self.0.join("next");
        std::fs::write(&draft, content).unwrap();
        std::fs::rename(draft, self.0.join(format!("{name}.{kind}"))).unwrap();
    }

    /// One Ticketry tool call from inside `thread`'s running turn.
    async fn call(&self, thread: &str, arguments: Value) -> Value {
        let answered = |row: &Value| row["method"] == "delegate_to_subtask";
        let before = self.trace().into_iter().filter(answered).count();
        self.signal(
            thread,
            "tool",
            &json!({"ticketry": true, "name": "delegate_to_subtask", "arguments": arguments})
                .to_string(),
        );
        for _ in 0..240 {
            if let Some(row) = self.trace().into_iter().filter(answered).nth(before) {
                assert_eq!(row["caller"], thread, "another thread made the call");
                return row["result"].clone();
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        panic!("delegate_to_subtask never answered");
    }
}

/// Waits until `column` of the run reads `wanted`; answers the last value.
async fn wait_run(harness: &Harness, run: &str, column: &str, wanted: &str) -> Option<String> {
    let sql = format!("SELECT {column} FROM agent_runs WHERE id = ?");
    let mut value = None;
    for _ in 0..120 {
        value = harness.text(&sql, run).await;
        if value.as_deref() == Some(wanted) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    value
}

/// The launch policy the tool resolves for the subtask: its type and state run
/// Codex. The parent's own launch names its provider and needs no binding.
async fn bind_subtask_to_codex(harness: &Harness) {
    use sea_orm::ConnectionTrait;
    let (issue_type, todo) = (fixture::ISSUE_TYPE, fixture::TODO);
    harness
        .database
        .execute_unprepared(&format!(
            r#"INSERT INTO worktracker_launchbinding
                (issue_type_id, state_id, prompt, required_skills, auto_start,
                 subtree_run_enabled, created_at, updated_at)
               VALUES ('{issue_type}', '{todo}', 'Build the ticket.', '[]', 0, 0,
                       CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
               INSERT OR REPLACE INTO app_settings (scope, "key", value, updated_at)
               VALUES ('host', 'provider_catalog', '{{"global_default":{{"provider":"codex"}}}}',
                       CURRENT_TIMESTAMP);"#
        ))
        .await
        .expect("seed the subtask's launch policy");
}

async fn hold(harness: &Harness, path: &Path, threads: Value) {
    use ticketry_chat_host::ChatEndpoint;
    let endpoint = harness.supervisor.endpoint().expect("the chat host is up");
    let facts = json!({"origin": endpoint.origin(), "environmentId": endpoint.environment_id(),
        "threads": threads, "home": super::t3_client::t3_home(&harness.settings.t3_data_dir)});
    std::fs::write(path, facts.to_string()).unwrap();
    let deadline = std::time::Instant::now() + HOLD_LIMIT;
    while path.exists() && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// [overhaul-950 live] One call launches one child on the subtask; the child
/// is verified, live and openable; the parent keeps its turn and receives the
/// result; neither ticket moves.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by studio/scripts/subtask-delegation-live.sh"]
async fn delegated_subtask_runs_as_a_verified_child() {
    let codex = ScriptedCodex::from_environment();
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    bind_subtask_to_codex(&harness).await;
    let (ticket, subtask) = (&TICKETS[2], &TICKETS[1]);
    let revision = "SELECT state_id || '/' || state_revision FROM worktracker_issue WHERE id = ?";
    let states = [
        harness.text(revision, ticket.task_id).await,
        harness.text(revision, subtask.task_id).await,
    ];

    let (parent_run, parent_thread) = launch_chat(&mut harness, ticket).await;
    let parent_turn = codex
        .wait("the parent's turn", |row| {
            row["method"] == "turn/start" && row["id"] == parent_thread.as_str()
        })
        .await;
    for _ in 0..60 {
        if run_statuses(&harness.t3.thread(&parent_thread).await) == ["running"] {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    // Refusals first: nothing may reach T3.
    let request = |subtask: &str, id: &str| json!({"subtask": subtask, "brief": "Reply with the word OK.", "client_request_id": id});
    let unrelated = codex
        .call(&parent_thread, request(TICKETS[0].key, "unrelated"))
        .await;
    let mut in_worktree = request(subtask.key, "worktree");
    in_worktree["workspace"] = json!("worktree");
    let worktree = codex.call(&parent_thread, in_worktree).await;
    let mut other_model = request(subtask.key, "model");
    other_model["model"] = json!("another-model");
    let model = codex.call(&parent_thread, other_model).await;
    let untouched = harness.count("SELECT COUNT(*) FROM t3_delegations").await == 0
        && harness.t3.thread(&parent_thread).await["projection"]["subagents"] == json!([]);

    let mut answer = codex
        .call(&parent_thread, request(subtask.key, "req-1"))
        .await;
    for _ in 0..5 {
        if answer["state"] != "pending" {
            break;
        }
        answer = codex
            .call(&parent_thread, request(subtask.key, "req-1"))
            .await;
    }
    assert_eq!(answer["state"], "launched", "{answer}");
    let child_run = answer["agent_run_id"].as_str().unwrap().to_owned();
    let child_thread = answer["child_thread_id"].as_str().unwrap().to_owned();
    let repeated = codex
        .call(&parent_thread, request(subtask.key, "req-1"))
        .await;
    let busy = codex
        .call(&parent_thread, request(subtask.key, "req-2"))
        .await;

    let child_turn = codex
        .wait("the child's turn", |row| {
            row["method"] == "turn/start" && row["id"] == child_thread.as_str()
        })
        .await;
    let live = wait_run(&harness, &child_run, "status", "running").await;
    let child_row = harness
        .text(
            "SELECT host || '/' || scope || '/' || issue_id || '/' || t3_thread_id
             FROM agent_runs WHERE id = ? AND ended_at IS NULL",
            &child_run,
        )
        .await;
    let parent = harness.t3.thread(&parent_thread).await["projection"].clone();
    let child = harness.t3.thread(&child_thread).await["projection"].clone();

    if let Ok(path) = std::env::var("TICKETRY_DELEGATION_HOLD") {
        let threads = json!({&parent_run: &parent_thread, &child_run: &child_thread});
        hold(&harness, Path::new(&path), threads).await;
    }

    codex.signal(&child_thread, "finish", "");
    let delivered = codex
        .wait("the child's result in the parent", |row| {
            row["id"] == parent_thread.as_str()
                && row["method"] == "turn/steer"
                && row["input"].to_string().contains("CHILD_RESULT_4086")
        })
        .await;
    let after = harness.t3.thread(&parent_thread).await;
    let parent_runs = run_statuses(&after);
    let child_runs = run_statuses(&harness.t3.thread(&child_thread).await);
    let parent_open = harness
        .text(
            "SELECT id FROM agent_runs WHERE id = ? AND ended_at IS NULL",
            &parent_run,
        )
        .await
        .is_some();
    let states_after = [
        harness.text(revision, ticket.task_id).await,
        harness.text(revision, subtask.task_id).await,
    ];
    let child_turns = codex
        .trace()
        .into_iter()
        .filter(|row| row["method"] == "turn/start" && row["id"] == child_thread.as_str())
        .count();
    let child_servers = harness.server_of(&child_run).await;
    report(
        "delegated_subtask_runs_as_a_verified_child",
        json!({"refused": {"unrelated": unrelated["error"], "worktree": worktree["error"],
                   "model": model["error"], "second_request": busy["error"]},
               "nothing_sent_by_refusals": untouched, "answer": answer, "repeat_is_same": repeated == answer,
               "child_run": child_row, "child_status": live, "child_turns": child_turns,
               "parent_subagents": parent["subagents"].as_array().map(Vec::len),
               "lineage": child["thread"]["lineage"], "forked_from": child["thread"]["forkedFrom"],
               "shared_folder": child_turn["cwd"] == parent_turn["cwd"],
               "own_server": child_servers.is_some(), "result_delivered": delivered["method"],
               "parent_runs": parent_runs, "child_runs": child_runs, "parent_open": parent_open,
               "states": states, "states_after": states_after}),
    );
    harness.shutdown().await;

    assert_eq!(unrelated["error"], "not_a_subtask");
    assert_eq!(worktree["error"], "workspace_not_supported");
    assert_eq!(model["error"], "model_not_permitted");
    assert!(untouched, "a refused call reserved or reached T3");
    assert_eq!(answer["target_key"], subtask.key);
    assert_eq!(repeated, answer);
    assert_eq!(busy["error"], "subtask_busy");
    assert_eq!(
        child_row.as_deref(),
        Some(format!("t3_thread/task/{}/{child_thread}", subtask.task_id).as_str())
    );
    assert_eq!(live.as_deref(), Some("running"));
    assert_eq!(child_turns, 1);
    assert_eq!(parent["subagents"].as_array().map(Vec::len), Some(1));
    assert_eq!(parent["subagents"][0]["id"], answer["delegated_task_id"]);
    assert_eq!(
        parent["subagents"][0]["childThreadId"],
        child_thread.as_str()
    );
    assert_eq!(
        child["thread"]["lineage"]["parentThreadId"],
        parent_thread.as_str()
    );
    assert_eq!(
        child["thread"]["forkedFrom"]["nodeId"],
        answer["delegated_task_id"]
    );
    assert_eq!(child_turn["cwd"], parent_turn["cwd"]);
    assert!(
        child_servers.is_none(),
        "the child got a run server of its own"
    );
    assert_eq!(parent_runs, ["running"]);
    assert_eq!(child_runs, ["completed"]);
    assert!(parent_open, "the parent run ended");
    assert_eq!(states, states_after, "a workflow state moved");
    assert_eq!(
        fixture::TODO,
        states[0].as_deref().unwrap().split('/').next().unwrap()
    );
}

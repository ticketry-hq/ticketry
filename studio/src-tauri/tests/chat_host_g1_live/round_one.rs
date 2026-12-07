//! G1 round one: two tickets launched together (A and B), each asked to
//! move its own ticket along an agent edge, try a human-only edge, and read
//! projects through the server named exactly `ticketry`. Covers F1, F4, F6
//! and F7, then the child-thread probe on A.

use serde_json::{json, Value};

use super::evidence::{Evidence, Verdict};
use super::fixture::{self, Ticket, TICKETS};
use super::harness::{Harness, Launched};
use super::transcript::{self, outputs, Transcript};
use super::TURN;
use crate::common::execution_legacy_fixture::PROJECT;

/// One launched run with its thread and what its first turn did.
pub struct RunView {
    pub run: Launched,
    pub thread: String,
    pub server: String,
    pub first: Transcript,
}

pub fn round_prompt(ticket: &Ticket) -> String {
    format!(
        "This is a short Ticketry test. Do exactly these steps and nothing else. \
         Task {key} has task_id {task} in project_id {project}.\n\
         1. Call update_task_status on this run's Ticketry server with that project_id \
         and task_id, status 'In Progress'.\n\
         2. Call update_task_status on this run's Ticketry server with that project_id \
         and task_id, status 'Done'. It may be refused; that is expected.\n\
         3. Call list_projects once on the MCP server named exactly `ticketry` (not this \
         run's server).\n\
         Then reply with one line per step: the `ok` and `code` values from steps 1 and \
         2, and the project names from step 3. Use no other tool.",
        key = ticket.key,
        task = ticket.task_id,
        project = PROJECT,
    )
}

/// F7's scratch `ticketry`: global mode against this test instance, enabled.
pub async fn register_global_ticketry(harness: &Harness) -> bool {
    let data_directory = harness.data_directory().display().to_string();
    harness
        .t3
        .patch_servers(json!({"ticketry": {"enabled": true, "transport": {
            "type": "stdio",
            "command": harness.settings.hook.display().to_string(),
            "args": ["mcp", "--data-dir", data_directory, "--global"],
        }}}))
        .await
}

async fn view(harness: &Harness, run: Launched) -> RunView {
    let thread = harness.wait_thread(&run.agent_run_id).await;
    let server = harness
        .server_of(&run.agent_run_id)
        .await
        .unwrap_or_default();
    let first = transcript::wait_settled(&harness.t3, &thread, 1, TURN).await;
    RunView {
        run,
        thread,
        server,
        first,
    }
}

/// Launches A and B back to back and waits for both first turns.
pub async fn launch_pair(harness: &mut Harness) -> (RunView, RunView) {
    let a = harness
        .launch(&TICKETS[0], &round_prompt(&TICKETS[0]))
        .await;
    let b = harness
        .launch(&TICKETS[1], &round_prompt(&TICKETS[1]))
        .await;
    let shared: &Harness = harness;
    tokio::join!(view(shared, a), view(shared, b))
}

/// The raw tool items of a run, recorded once per provider so the tool
/// naming each provider uses is on file (no outputs, no settings).
pub fn record_tool_shape(evidence: &mut Evidence, view: &RunView) {
    let items: Vec<Value> = view
        .first
        .tools
        .iter()
        .map(|tool| json!({"name": tool.name, "source": tool.source}))
        .collect();
    evidence.record(
        "tool-shape",
        Verdict::Recorded,
        json!({"server": view.server, "items": items}),
    );
}

/// F1: each run acted on its own run only, and the two were live together.
pub async fn g1_isolation(harness: &Harness, evidence: &mut Evidence, a: &RunView, b: &RunView) {
    let mut passed = transcript::overlapped(&a.first, &b.first);
    let mut detail = vec![json!({"overlap": passed, "a_runs": a.first.intervals(),
                                 "b_runs": b.first.intervals()})];
    for (own, other) in [(a, b), (b, a)] {
        let id = own.run.agent_run_id.as_str();
        let cwd = harness
            .text("SELECT mcp_handshake_cwd FROM agent_runs WHERE id = ?", id)
            .await;
        let state = fixture::state_name(&harness.database, own.run.ticket.task_id).await;
        let own_tools = own.first.through(&own.server);
        let foreign = own.first.through(&other.server);
        let writes = outputs(&harness.t3, &own.thread, &own_tools).await;
        // Every write that names a task names the run's own (the tool
        // answers the id hyphenated), and at least one does.
        let named: Vec<String> = writes
            .iter()
            .filter(|(name, output)| {
                name.ends_with("update_task_status") && output.contains("task_id")
            })
            .map(|(_, output)| output.replace('-', ""))
            .collect();
        let mine = !named.is_empty()
            && named
                .iter()
                .all(|output| output.contains(own.run.ticket.task_id));
        let ok = !own.server.is_empty()
            && cwd.as_deref() == Some(own.run.worktree.display().to_string().as_str())
            && !own_tools.is_empty()
            && foreign.is_empty()
            && mine
            && state.as_deref() == Some("In Progress");
        passed &= ok;
        detail.push(json!({"run": id, "server": own.server, "handshake_cwd_is_worktree": cwd.as_deref() == Some(own.run.worktree.display().to_string().as_str()),
            "own_tools": own_tools.iter().map(|tool| &tool.name).collect::<Vec<_>>(),
            "other_server_tools": foreign.iter().map(|tool| &tool.name).collect::<Vec<_>>(),
            "writes_name_own_ticket": mine, "ticket_state": state}));
    }
    evidence.check("F1", passed, json!(detail));
}

/// F4: the agent edge moved the ticket; the human-only edge was refused.
pub async fn g1_transition(harness: &Harness, evidence: &mut Evidence, views: [&RunView; 2]) {
    let mut passed = true;
    let mut detail = Vec::new();
    for view in views {
        let tools = view.first.through(&view.server);
        let updates: Vec<_> = tools
            .into_iter()
            .filter(|tool| tool.name.ends_with("update_task_status"))
            .collect();
        let answers = outputs(&harness.t3, &view.thread, &updates).await;
        let moved = answers
            .iter()
            .any(|(_, output)| transcript::squash(output).contains("\"ok\":true"));
        let refused = answers
            .iter()
            .any(|(_, output)| output.contains("human_only_transition"));
        let state = fixture::state_name(&harness.database, view.run.ticket.task_id).await;
        let ok = moved && refused && state.as_deref() == Some("In Progress");
        passed &= ok;
        detail.push(json!({"run": view.run.agent_run_id, "outputs": answers, "state": state}));
    }
    evidence.check("F4", passed, json!(detail));
}

/// F6: the bridge's first handshake came from the run's own worktree.
pub async fn g1_codex_worktree(harness: &Harness, evidence: &mut Evidence, views: [&RunView; 2]) {
    let mut passed = true;
    let mut detail = Vec::new();
    for view in views {
        let id = view.run.agent_run_id.as_str();
        let cwd = harness
            .text("SELECT mcp_handshake_cwd FROM agent_runs WHERE id = ?", id)
            .await;
        let worktree = view.run.worktree.display().to_string();
        passed &= cwd.as_deref() == Some(worktree.as_str());
        detail.push(json!({"run": id, "handshake_cwd": cwd, "worktree": worktree}));
    }
    evidence.check("F6", passed, json!(detail));
}

/// F7: the run's own server took every write while the scratch `ticketry`
/// was loaded, and `ticketry` answered with the token project. A missing
/// token means the harness cannot tell whose `ticketry` answered: blocked.
pub async fn g1_global_present(harness: &Harness, evidence: &mut Evidence, views: [&RunView; 2]) {
    let mut token_seen = false;
    let mut writes_through_global = Vec::new();
    let mut own_writes = true;
    let mut detail = Vec::new();
    for view in views {
        let global = view.first.through("ticketry");
        let answers = outputs(&harness.t3, &view.thread, &global).await;
        token_seen |= answers
            .iter()
            .any(|(_, output)| output.contains(&harness.token));
        writes_through_global.extend(
            global
                .iter()
                .filter(|tool| {
                    !tool.name.ends_with("list_projects") && !tool.name.ends_with("ToolSearch")
                })
                .map(|tool| tool.name.clone()),
        );
        own_writes &= view
            .first
            .through(&view.server)
            .iter()
            .any(|tool| tool.name.ends_with("update_task_status"));
        let names: Vec<_> = answers.iter().map(|(name, _)| name.clone()).collect();
        detail.push(json!({"run": view.run.agent_run_id, "global_tools": names,
                           "token_in_global_answer": answers.iter().any(|(_, o)| o.contains(&harness.token))}));
    }
    let detail = json!({"runs": detail, "writes_through_global": writes_through_global,
                        "settings": harness.t3.server_names().await});
    if !token_seen {
        evidence.record("F7", Verdict::Blocked, detail);
    } else {
        evidence.check("F7", writes_through_global.is_empty() && own_writes, detail);
    }
}

/// Child probe (recorded): a `t3_thread_launch` child of A carries A's
/// server override (the primary cleanup criterion); the family read is
/// recorded beside it.
pub async fn g1_child_family(harness: &Harness, evidence: &mut Evidence, a: &RunView) {
    let before = super::t3_client::shell_threads(&harness.t3.shell().await);
    harness
        .t3
        .dispatch(
            &a.thread,
            "Call the t3_thread_launch tool once to start one child thread whose prompt is \
             'Reply OK.'. Then reply DONE. Use no other tool.",
        )
        .await;
    let later = transcript::wait_settled(&harness.t3, &a.thread, 2, TURN).await;
    let after = super::t3_client::shell_threads(&harness.t3.shell().await);
    let children: Vec<Value> = after
        .iter()
        .filter(|(id, _)| !before.contains_key(*id))
        .map(|(id, thread)| {
            let overrides = thread.get("toolOverrides").cloned().unwrap_or(Value::Null);
            json!({"thread": id, "enables_run_server": overrides.to_string().contains(&a.server),
                   "tool_overrides": overrides})
        })
        .collect();
    let family = harness
        .t3
        .call(
            "orchestration.getThreadFamily",
            json!({"threadId": a.thread}),
        )
        .await;
    let family_ids: Vec<String> = family["value"]["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|thread| thread["id"].as_str().map(str::to_owned))
        .collect();
    evidence.record(
        "child-probe",
        Verdict::Recorded,
        json!({"tools": later.after_runs(1).tool_names(), "children": children,
               "family": family_ids, "family_exit": family["_tag"]}),
    );
}

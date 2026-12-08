//! Opt-in: Phase 3 acceptance (plan §8, LLD S7) against the real pinned
//! `t3@0.1.14`, through `execute_launch_delivery`, the delivery Run item, Run
//! now and auto-start share. CI never runs it; the deterministic cases are
//! overhaul 926 to 930.
//!
//! ```text
//! HOME=<scratch home> TICKETRY_T3_LIVE_EXECUTABLE=<guarded t3 wrapper> \
//! TICKETRY_T3_LIVE_BINARY=<scratch t3> TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> \
//! TICKETRY_T3_LIVE_PORT=47331..47336 TICKETRY_G1_HOOK=<target>/debug/ticketry-hook \
//! TICKETRY_G1_PROVIDER=claude|codex \
//!   <the built ticket_chat_acceptance_live binary> --ignored --nocapture --test-threads=1
//! ```
//!
//! HOME must be scratch: the sidecar passes only HOME (not CLAUDE_CONFIG_DIR
//! or CODEX_HOME) to t3 and its providers. The terminal side is scripted.
//! Steps that need an agent turn are reported as `not_exercised` with the
//! reason; each case prints one `P3-LIVE <case> <json>` line, with no
//! bearer, grant or connect URL in it.

mod common;

#[path = "chat_host_g1_live/fixture.rs"]
#[allow(dead_code)]
mod fixture;
#[path = "ticket_chat_acceptance_live/harness.rs"]
mod harness;
#[path = "ticket_chat_acceptance_live/scripted_terminal.rs"]
mod scripted_terminal;
#[path = "ticket_chat_acceptance_live/sidecar.rs"]
mod sidecar;
#[path = "chat_host_g1_live/t3_client.rs"]
#[allow(dead_code)]
mod t3_client;

use std::time::Duration;

use sea_orm::ConnectionTrait;
use serde_json::{json, Value};
use ticketry_chat_host::ChatHostStatus;
use ticketry_runs::RunHostKind;

use fixture::TICKETS;
use harness::{Harness, LiveSettings};
use scripted_terminal::Moment;

const TURN_NEEDED: &str = "needs a signed-in agent turn; the scratch provider home is signed out";

fn report(case: &str, facts: Value) {
    eprintln!("P3-LIVE {case} {facts}");
}

/// The first string under `key` anywhere in `value`.
fn find(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Object(map) => map
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| map.values().find_map(|inner| find(inner, key))),
        Value::Array(items) => items.iter().find_map(|inner| find(inner, key)),
        _ => None,
    }
}

/// The status of each run T3 lists for a thread (no ids, no text).
fn run_statuses(value: &Value) -> Vec<String> {
    fn runs(value: &Value) -> Option<&Vec<Value>> {
        match value {
            Value::Object(map) => map
                .get("runs")
                .and_then(Value::as_array)
                .or_else(|| map.values().find_map(runs)),
            _ => None,
        }
    }
    runs(value)
        .map(|runs| {
            runs.iter()
                .map(|run| run["status"].as_str().unwrap_or("?").to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// The folder and branch T3 recorded for the run's thread, once T3 has
/// answered its launch.
async fn thread_folder(
    harness: &Harness,
    run: &str,
    thread: &str,
) -> (Option<String>, Option<String>) {
    harness.wait_launched(run).await;
    let projection = harness.t3.thread(thread).await;
    (
        find(&projection, "worktreePath"),
        find(&projection, "branch"),
    )
}

/// The run's state once its first turn has had time to settle or fail.
async fn run_state(harness: &Harness, run: &str) -> Value {
    tokio::time::sleep(Duration::from_secs(8)).await;
    let read = |column: &str| format!("SELECT {column} FROM agent_runs WHERE id = ?");
    json!({
        "ended": harness.text(&read("ended_at"), run).await.is_some(),
        "status": harness.text(&read("status"), run).await,
        "attention_reason": harness.text(&read("attention_reason"), run).await,
    })
}

/// Waits until the run's cleanup is confirmed; answers the last state.
async fn wait_confirmed(harness: &Harness, run: &str) -> Option<String> {
    let mut state = None;
    for _ in 0..120 {
        state = harness.cleanup_state(run).await;
        if state.as_deref() == Some("confirmed") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    state
}

async fn launch_chat(harness: &mut Harness, ticket: &fixture::Ticket) -> (String, String) {
    let press = harness.press(ticket, Some("t3_thread")).await;
    let (_, launched) = harness.deliver_when_ready(&press).await;
    let launched = launched.expect("the chat run starts");
    assert_eq!(launched.host, RunHostKind::T3Thread);
    let thread = harness
        .wait_thread(&launched.agent_run_id)
        .await
        .unwrap_or_else(|error| panic!("no thread: {error:?}"));
    let launch = harness.wait_launched(&launched.agent_run_id).await;
    assert_eq!(
        launch.as_deref(),
        Some("accepted"),
        "T3 did not accept the launch"
    );
    (launched.agent_run_id, thread)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn replacement_terminal_to_chat() {
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    let ticket = &TICKETS[0];
    let first = harness.press(ticket, Some("terminal")).await;
    let terminal = harness
        .deliver(&first)
        .await
        .expect("the terminal agent starts");
    assert_eq!(terminal.host, RunHostKind::Terminal);
    assert!(harness.terminal.is_running(&terminal.agent_run_id));

    let (chat, thread) = launch_chat(&mut harness, ticket).await;
    let kills = harness.terminal.kills.lock().unwrap().clone();
    let (folder, branch) = thread_folder(&harness, &chat, &thread).await;
    let server = harness.server_of(&chat).await;
    let registered = harness.t3.server_names().await;
    let worktree = harness.checkout.worktree(ticket).display().to_string();
    let killed_before_start = matches!(kills.as_slice(),
        [kill] if kill.agent_run_id == terminal.agent_run_id
            && kill.chat_prepared == 1 && kill.chat_sent == 0 && kill.servers_registered == 0);
    report(
        "replacement_terminal_to_chat",
        json!({"kills": Moment::facts(&kills), "killed_once_with_destination_prepared_and_nothing_sent_to_t3":
               killed_before_start, "terminal_live": harness.terminal.is_running(&terminal.agent_run_id),
               "thread_folder": folder, "worktree": worktree, "branch": branch,
               "server_registered": server.as_ref().is_some_and(|name| registered.contains_key(name)),
               "chat_run": run_state(&harness, &chat).await,
               "refused_destination_leaves_terminal_live": "covered by overhaul-926 (fake host)"}),
    );
    harness.shutdown().await;
    assert!(
        killed_before_start,
        "the terminal agent was not killed first"
    );
    assert_eq!(folder.as_deref(), Some(worktree.as_str()));
    assert!(server.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn replacement_chat_to_terminal() {
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    let ticket = &TICKETS[0];
    let (chat, _thread) = launch_chat(&mut harness, ticket).await;
    let before = run_state(&harness, &chat).await;
    let server = harness.server_of(&chat).await.expect("the run's server");

    let press = harness.press(ticket, Some("terminal")).await;
    let terminal = harness.deliver(&press).await;
    let starts = harness.terminal.starts.lock().unwrap().clone();
    let cleanup = harness.cleanup_state(&chat).await;
    let still_registered = harness.t3.server_names().await.contains_key(&server);
    let started_after_confirmation = matches!(starts.as_slice(),
        [start] if start.chat_unconfirmed == 0 && start.servers_registered == 0);
    report(
        "replacement_chat_to_terminal",
        json!({"chat_before": before, "terminal": terminal.as_ref().map(|run| run.host.as_str()),
               "starts": Moment::facts(&starts), "started_after_confirmation": started_after_confirmation,
               "chat_cleanup": cleanup, "server_still_in_t3": still_registered,
               "busy_chat_replaced_without_retry": {"not_exercised": TURN_NEEDED},
               "unconfirmed_settles_previous_run_unconfirmed": "covered by overhaul-927 (fake host)"}),
    );
    harness.shutdown().await;
    assert_eq!(terminal.map(|run| run.host), Ok(RunHostKind::Terminal));
    assert!(started_after_confirmation);
    assert!(!still_registered);
}

/// Waits until T3 lists the thread's turn and every turn has a final status.
async fn wait_turn_settled(harness: &Harness, thread: &str) -> Vec<String> {
    let mut statuses = Vec::new();
    for _ in 0..120 {
        statuses = run_statuses(&harness.t3.thread(thread).await);
        let settled = !statuses.is_empty()
            && statuses.iter().all(|status| {
                matches!(
                    status.as_str(),
                    "completed"
                        | "interrupted"
                        | "cancelled"
                        | "canceled"
                        | "failed"
                        | "rolled_back"
                        | "rolled-back"
                        | "rolledBack"
                )
            });
        if settled {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    statuses
}

/// [overhaul-928 live] D-28's order across a sidecar SIGKILL, the previous
/// chat run's turn settled before the kill: down, `chat_host_unavailable` with
/// nothing written; back, the cleanup confirms after the restart (a settled
/// turn confirms within the retry's own end, an unconfirmable one is refused
/// `previous_run_unconfirmed`); then a press starts on Chat. Before the S7
/// fix the cleanup never confirmed after the restart.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn serial_retry_after_sidecar_outage() {
    let case = "serial_retry_after_sidecar_outage";
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    let ticket = &TICKETS[1];
    let (previous, previous_thread) = launch_chat(&mut harness, ticket).await;
    let before_kill = wait_turn_settled(&harness, &previous_thread).await;
    // The watcher would confirm the cleanup on its own; held off, the
    // previous run's cleanup stays pending through the outage.
    harness.stop_watcher().await;
    ticketry_runs::end_chat_run(
        &harness.database,
        &previous,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .expect("a person's Stop");
    let pending = harness.cleanup_state(&previous).await;
    let killed = sidecar::kill_scratch_sidecar(&harness.settings);
    let left = sidecar::wait_status(&harness.supervisor, |status| {
        *status != ChatHostStatus::Ready
    })
    .await
    .is_some();
    let runs = harness.count("SELECT COUNT(*) FROM agent_runs").await;
    let effects = harness
        .count("SELECT COUNT(*) FROM runs_launch_effects")
        .await;
    let retry = harness.press(ticket, Some("t3_thread")).await;
    let during = harness.deliver(&retry).await.map(|run| run.agent_run_id);
    let nothing_written = harness.count("SELECT COUNT(*) FROM agent_runs").await == runs
        && harness
            .count("SELECT COUNT(*) FROM runs_launch_effects")
            .await
            == effects;
    sidecar::wait_ready(&harness.supervisor).await;
    // Back, with the previous run's cleanup still pending (the watcher is
    // off): D-28's second step. The retry's own end confirms a cleanup that
    // can confirm (a settled turn), and the retry then starts on Chat; only
    // one that cannot (a busy turn, which needs a signed-in provider) is
    // refused `previous_run_unconfirmed`, as overhaul-928 shows.
    let (waited, pending_retry) = harness.deliver_when_ready(&retry).await;
    let pending_retry = pending_retry.map(|run| run.agent_run_id);
    let cleanup_at_retry = harness.cleanup_state(&previous).await;
    // The watcher confirms the cleanup; the next press starts on Chat.
    harness.start_watcher();
    let cleanup = harness.wait_cleanup_confirmed(&previous).await;
    // What T3 says about the previous thread's runs after its restart.
    let previous_runs = run_statuses(&harness.t3.thread(&previous_thread).await);
    let server = harness.server_of(&previous).await;
    let restarted = json!({
        "environment_matches": harness.environment_matches(&previous).await,
        "server_row": harness.server_row(&previous).await,
        "server_in_t3": match &server {
            Some(server) => Some(harness.t3.server_names().await.contains_key(server)),
            None => None,
        },
        "cleanup_attempts": harness.cleanup_attempts(&previous).await,
        "end_and_confirm_now": harness.end_and_confirm(&previous).await,
        // Which restart rule the confirm used: a turn requested before this
        // start counts as stopped.
        "sidecar_started_at": std::fs::read(
            harness
                .settings
                .t3_data_dir
                .join("chat-host/t3-home/userdata/server-runtime.json"),
        )
        .ok()
        .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
        .and_then(|record| record.get("startedAt").cloned()),
    });
    let confirmed = harness.press(ticket, Some("t3_thread")).await;
    let (_, after) = harness.deliver_when_ready(&confirmed).await;
    let next = after.as_ref().map(|run| run.agent_run_id.clone());
    let thread = match &next {
        Ok(run) => harness.wait_thread(run).await.ok(),
        Err(_) => None,
    };
    let launch = match &next {
        Ok(run) => harness.wait_launched(run).await,
        Err(_) => None,
    };
    report(
        case,
        json!({"previous_turn_before_kill": before_kill,
               "previous_cleanup_before_outage": pending, "sidecar_killed": killed.is_ok(),
               "host_left_ready": left, "during_outage": during, "nothing_written": nothing_written,
               "refusals_while_recovering": waited, "back_with_cleanup_pending": pending_retry,
               "cleanup_at_retry": cleanup_at_retry, "previous_cleanup_after": cleanup,
               "previous_thread_runs_after_restart": previous_runs,
               "after_restart": restarted,
               "after_confirm": next, "next_has_thread": thread.is_some(), "next_launch": launch,
               "graph_run_and_campaign_child": "covered by tests/graph_run_service/chat_standing.rs and chat_campaign.rs"}),
    );
    harness.shutdown().await;
    assert!(killed.is_ok() && left, "the outage did not happen");
    assert_eq!(during, Err("chat_host_unavailable".to_owned()));
    assert!(nothing_written);
    match &pending_retry {
        Ok(_) => assert_eq!(cleanup_at_retry.as_deref(), Some("confirmed")),
        Err(code) => assert_eq!(code, "previous_run_unconfirmed"),
    }
    assert_eq!(cleanup.as_deref(), Some("confirmed"));
    assert!(
        next.is_ok() && thread.is_some(),
        "the retry did not start on Chat"
    );
    assert_eq!(launch.as_deref(), Some("accepted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn story_ideas_to_review_on_chat() {
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    let ticket = &TICKETS[1];
    let (chat, _thread) = launch_chat(&mut harness, ticket).await;
    let server = harness.server_of(&chat).await;
    let registered = harness.t3.server_names().await;
    let mut moves = Vec::new();
    for state in [fixture::IN_PROGRESS, fixture::DONE] {
        let moved = ticketry_work_management::transition(
            &harness.database,
            ticketry_work_management::TransitionWorkItem {
                id: ticket.task_id.to_owned(),
                target_state_id: state.to_owned(),
                origin: ticketry_work_management::TransitionOrigin::Human,
            },
            None,
        )
        .await;
        moves.push(moved.map_err(|error| error.to_string()).is_ok());
    }
    let reached = fixture::state_name(&harness.database, ticket.task_id).await;
    report(
        "story_ideas_to_review_on_chat",
        json!({"chat_run": run_state(&harness, &chat).await,
               "own_server_registered": server.as_ref().is_some_and(|name| registered.contains_key(name)),
               "person_moves_ok": moves, "reached": reached,
               "agent_transition_through_run_identity": {"not_exercised": TURN_NEEDED,
                   "covered_by": "overhaul-929 (fake host)"}}),
    );
    harness.shutdown().await;
    assert!(server.is_some());
    assert_eq!(reached.as_deref(), Some("Done"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn ended_thread_cannot_act_as_run() {
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    let ticket = &TICKETS[0];
    let (chat, _thread) = launch_chat(&mut harness, ticket).await;
    let server = harness.server_of(&chat).await.expect("the run's server");
    let before = harness.t3.server_names().await.contains_key(&server);
    ticketry_runs::end_chat_run(
        &harness.database,
        &chat,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .expect("a person's Stop");
    let cleanup = wait_confirmed(&harness, &chat).await;
    let after = harness.t3.server_names().await.contains_key(&server);
    let removed = harness
        .text(
            "SELECT removed_at FROM t3_run_servers WHERE agent_run_id = ?",
            &chat,
        )
        .await;
    report(
        "ended_thread_cannot_act_as_run",
        json!({"server_registered_while_live": before, "cleanup": cleanup,
               "server_in_t3_after_cleanup": after, "removed_recorded": removed.is_some(),
               "resumed_thread_write_refused": {"not_exercised": TURN_NEEDED,
                   "covered_by": "overhaul-930 (MCP refusal caller_run_inactive)"},
               "end_mid_launch_then_restart": {"not_exercised": "not scripted in this file",
                   "covered_by": "ticketry-chat-host launch recovery tests"}}),
    );
    harness.shutdown().await;
    assert!(before);
    assert_eq!(cleanup.as_deref(), Some("confirmed"));
    assert!(!after && removed.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn chat_default_without_task_worktree() {
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    let ticket = &TICKETS[2];
    harness
        .database
        .execute_unprepared(&format!(
            "DELETE FROM worktrees WHERE task_id = '{}';
             INSERT INTO app_settings (scope, \"key\", value, updated_at) VALUES
             ('host', 'instant_launch', '{{\"initial_prompt\":\"\",\"auto_close\":false,\
             \"default_host\":\"t3_thread\"}}', CURRENT_TIMESTAMP)",
            ticket.task_id
        ))
        .await
        .unwrap();
    let press = harness.press(ticket, None).await;
    let (_, launched) = harness.deliver_when_ready(&press).await;
    let launched = launched.expect("the default host starts the run");
    let thread = harness.wait_thread(&launched.agent_run_id).await.ok();
    let (folder, branch) = match &thread {
        Some(thread) => thread_folder(&harness, &launched.agent_run_id, thread).await,
        None => (None, None),
    };
    let repository = harness.checkout.repository.display().to_string();
    report(
        "chat_default_without_task_worktree",
        json!({"host": launched.host.as_str(), "thread": thread.is_some(),
               "thread_folder": folder, "module_checkout": repository, "branch": branch,
               "chat_run": run_state(&harness, &launched.agent_run_id).await}),
    );
    harness.shutdown().await;
    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(folder.as_deref(), Some(repository.as_str()));
    assert_eq!(branch.as_deref(), Some("main"));
}

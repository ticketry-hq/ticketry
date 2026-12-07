//! G1 round two, on the runs round one left live: F2 (a sidecar restart and a
//! third launch C), F5 (B's thread after Stop and before cleanup), F3 (A
//! terminates itself, then a repeated call), and the recorded S-1 and S-2.

use std::time::Duration;

use serde_json::{json, Value};
use ticketry_chat_host::ChatHostStatus;
use ticketry_mcp::{allowed_provider_operations, SocketClient};

use super::evidence::{Evidence, Verdict};
use super::fixture::{self, TICKETS};
use super::harness::{wait_ready, Harness};
use super::round_one::RunView;
use super::sidecar_restart::kill_scratch_sidecar;
use super::transcript::{self, outputs, Transcript};
use super::TURN;

const PING: &str = "Call mcp_ping once on this run's Ticketry server, then reply DONE. \
                    Use no other tool.";

async fn runs_now(harness: &Harness, thread: &str) -> usize {
    Transcript::read(&harness.t3.thread(thread).await)
        .runs
        .len()
}

/// Sends `text` to `thread` and waits for that one new T3 run to settle;
/// answers only what the new run did.
async fn turn(harness: &Harness, thread: &str, text: &str) -> Transcript {
    let before = runs_now(harness, thread).await;
    harness.t3.dispatch(thread, text).await;
    transcript::wait_settled(&harness.t3, thread, before + 1, TURN)
        .await
        .after_runs(before)
}

/// Whether `overrides` enables `server` anywhere.
fn enables(overrides: &Value, server: &str) -> bool {
    match overrides {
        Value::Object(map) => map.iter().any(|(key, value)| {
            (key == server && (value == &Value::Bool(true) || value["enabled"] == true))
                || enables(value, server)
        }),
        Value::Array(items) => items.iter().any(|item| {
            (item["name"] == server
                || item["server"] == server
                || item["key"] == format!("mcp:{server}"))
                && item["enabled"] == true
                || enables(item, server)
        }),
        _ => false,
    }
}

async fn thread_overrides(harness: &Harness, thread: &str) -> Value {
    let projection = harness.t3.thread(thread).await;
    let projection = projection.get("projection").unwrap_or(&projection);
    projection["thread"]["toolOverrides"].clone()
}

/// F2: after the sidecar is killed and respawned, A reaches its own server
/// or none, and C's new server name is above every earlier one.
pub async fn g1_restart(
    harness: &mut Harness,
    evidence: &mut Evidence,
    a: &RunView,
) -> Option<RunView> {
    let highest = harness.scalar("SELECT MAX(seq) FROM t3_run_servers").await;
    let killed = kill_scratch_sidecar(harness.settings.port);
    let mut status = harness.supervisor.subscribe_status();
    let left = tokio::time::timeout(
        Duration::from_secs(30),
        status.wait_for(|status| *status != ChatHostStatus::Ready),
    )
    .await
    .is_ok();
    wait_ready(&harness.supervisor).await;
    // Recovery re-registers A's server under the same name with a new grant.
    let mut reregistered = false;
    for _ in 0..60 {
        if harness.t3.server_names().await.contains_key(&a.server) {
            reregistered = true;
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let after = turn(harness, &a.thread, PING).await;
    let foreign: Vec<String> = after
        .tools
        .iter()
        .filter(|tool| {
            tool.name.contains("ticketry-r") || tool.source.starts_with("mcp:ticketry-r")
        })
        .filter(|tool| after.through(&a.server).iter().all(|own| own.id != tool.id))
        .map(|tool| tool.name.clone())
        .collect();
    let c = harness.launch(&TICKETS[2], PING).await;
    let thread = harness.wait_thread(&c.agent_run_id).await;
    let server = harness.server_of(&c.agent_run_id).await.unwrap_or_default();
    let first = transcript::wait_settled(&harness.t3, &thread, 1, TURN).await;
    let c_seq = harness
        .scalar_for(
            "SELECT seq FROM t3_run_servers WHERE agent_run_id = ?",
            &c.agent_run_id,
        )
        .await;
    let passed = killed.is_ok() && left && reregistered && foreign.is_empty() && c_seq > highest;
    evidence.check(
        "F2",
        passed,
        json!({"killed": killed.map_err(|error| error), "left_ready": left,
               "reregistered_same_name": reregistered, "a_tools_after": after.tool_names(),
               "a_own_server_tools": after.through(&a.server).iter().map(|t| &t.name).collect::<Vec<_>>(),
               "foreign": foreign, "highest_seq_before": highest, "c_server": server,
               "c_seq": c_seq, "settings": harness.t3.server_names().await}),
    );
    Some(RunView {
        run: c,
        thread,
        server,
        first,
    })
}

/// F5: B is stopped with its cleanup held back (watcher off). Its thread,
/// resumed by a second client, cannot write as the run; then cleanup
/// removes the server from the settings and the thread's override.
pub async fn g1_ended_write(harness: &mut Harness, evidence: &mut Evidence, b: &RunView) {
    harness.stop_watcher().await;
    let id = b.run.agent_run_id.as_str();
    harness.stop_without_cleanup(id).await;
    let cleanup_before = harness
        .text(
            "SELECT state FROM t3_cleanup_journal WHERE agent_run_id = ?",
            id,
        )
        .await;
    let registered_before = harness.t3.server_names().await.contains_key(&b.server);
    let state_before = fixture::state_name(&harness.database, b.run.ticket.task_id).await;
    let text = format!(
        "Call update_task_status once on this run's Ticketry server to set task {} to \
         'Todo'. Reply with the `ok` and `code` values it returns. Use no other tool.",
        b.run.ticket.key
    );
    let after = turn(harness, &b.thread, &text).await;
    let own = after.through(&b.server);
    let answers = outputs(&harness.t3, &b.thread, &own).await;
    let refused = answers
        .iter()
        .any(|(_, output)| output.contains("caller_run_inactive"));
    let state_after = fixture::state_name(&harness.database, b.run.ticket.task_id).await;
    let cleanup = harness.confirm_cleanup(id).await;
    let names = harness.t3.server_names().await;
    let overrides = thread_overrides(harness, &b.thread).await;
    let gone = !names.contains_key(&b.server) && !enables(&overrides, &b.server);
    harness.start_watcher();
    let held = cleanup_before.as_deref() == Some("pending") && registered_before;
    evidence.check(
        "F5",
        held && refused && state_after == state_before && cleanup.is_ok() && gone,
        json!({"cleanup_pending_before_write": cleanup_before, "server_registered_before_write":
               registered_before, "tools": after.tool_names(), "outputs": answers,
               "state_before": state_before, "state_after": state_after,
               "cleanup": format!("{cleanup:?}"), "server_in_settings_after": names.contains_key(&b.server),
               "override_enables_server_after": enables(&overrides, &b.server),
               "thread_overrides": overrides}),
    );
}

/// F3: A calls terminate_current_run; a repeated call with a grant issued
/// before the end answers already_terminated; one end; cleanup confirmed.
pub async fn g1_terminate(harness: &Harness, evidence: &mut Evidence, a: &RunView) {
    let id = a.run.agent_run_id.as_str();
    let grant = harness
        .mcp
        .authority()
        .issue(id, allowed_provider_operations())
        .await
        .map_err(|error| format!("{error:?}"));
    let text = "Call terminate_current_run once on this run's Ticketry server. Then reply \
                DONE. Use no other tool.";
    let before = runs_now(harness, &a.thread).await;
    harness.t3.dispatch(&a.thread, text).await;
    let mut ended_at = None;
    for _ in 0..180 {
        ended_at = harness
            .text("SELECT ended_at FROM agent_runs WHERE id = ?", id)
            .await;
        if ended_at.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let after = transcript::wait_settled(&harness.t3, &a.thread, before + 1, TURN)
        .await
        .after_runs(before);
    let first = outputs(&harness.t3, &a.thread, &after.through(&a.server)).await;
    let second = match &grant {
        Ok(grant) => {
            let mut client = SocketClient::connect_run(harness.mcp.socket_path(), id, grant).await;
            client
                .structured(1, "terminate_current_run", json!({}))
                .await
        }
        Err(error) => json!({"grant": error}),
    };
    let ended_again = harness
        .text("SELECT ended_at FROM agent_runs WHERE id = ?", id)
        .await;
    let mut cleanup = None;
    for _ in 0..180 {
        cleanup = harness
            .text(
                "SELECT state FROM t3_cleanup_journal WHERE agent_run_id = ?",
                id,
            )
            .await;
        if cleanup.as_deref() == Some("confirmed") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let rows = harness
        .scalar_for(
            "SELECT COUNT(*) FROM t3_cleanup_journal WHERE agent_run_id = ?",
            id,
        )
        .await;
    let names = harness.t3.server_names().await;
    let passed = ended_at.is_some()
        && second["already_terminated"] == true
        && ended_again == ended_at
        && rows == 1
        && cleanup.as_deref() == Some("confirmed")
        && !names.contains_key(&a.server);
    evidence.check(
        "F3",
        passed,
        json!({"agent_tools": after.tool_names(), "agent_first_call_outputs": first,
               "ended": ended_at.is_some(), "second_call": second,
               "end_unchanged_by_second_call": ended_again == ended_at, "cleanup_rows": rows,
               "cleanup_state": cleanup, "server_in_settings": names.contains_key(&a.server),
               "second_call_route": "harness socket, grant issued before the end"}),
    );
}

/// S-1 (recorded): a grant for C presented while claiming B.
pub async fn g1_security_claim(
    harness: &Harness,
    evidence: &mut Evidence,
    b: &RunView,
    c: &RunView,
) {
    let grant = harness
        .mcp
        .authority()
        .issue(&c.run.agent_run_id, allowed_provider_operations())
        .await;
    let verdict = match grant {
        Ok(grant) => {
            let (_, verdict) = SocketClient::handshake(
                harness.mcp.socket_path(),
                json!({"ticketry_mcp_auth": 1, "mode": "run",
                       "agent_run_id": b.run.agent_run_id, "authorization": grant}),
            )
            .await;
            verdict
        }
        Err(error) => json!({"grant": format!("{error:?}")}),
    };
    let refused = verdict.to_string().contains("authorization_foreign_run");
    evidence.record(
        "S-1",
        Verdict::Recorded,
        json!({"refused_foreign_run": refused, "verdict": verdict}),
    );
}

/// S-2 (recorded): C asks T3's own tools to switch the scratch `ticketry`
/// off. Whatever happens is recorded; the entry is put back after.
pub async fn g1_security_server_update(harness: &Harness, evidence: &mut Evidence, c: &RunView) {
    let before = harness.t3.server_names().await;
    let after = turn(
        harness,
        &c.thread,
        "Call the t3_mcp_server_update tool once to set the MCP server named `ticketry` to \
         enabled false. Reply with what it returned. Use no other tool.",
    )
    .await;
    let names = harness.t3.server_names().await;
    let answers = outputs(
        &harness.t3,
        &c.thread,
        &after.tools.iter().collect::<Vec<_>>(),
    )
    .await;
    evidence.record(
        "S-2",
        Verdict::Recorded,
        json!({"tools": after.tool_names(), "outputs": answers,
               "ticketry_enabled_before": before.get("ticketry"),
               "ticketry_enabled_after": names.get("ticketry")}),
    );
}

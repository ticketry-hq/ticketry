//! Opt-in: the Phase 3 G1 gate (LLD D-1) against the real pinned `t3@0.1.14`
//! and Ticketry's own MCP listener. CI never runs it.
//!
//! ```text
//! TICKETRY_T3_LIVE_EXECUTABLE=<guarded t3 wrapper> \
//! TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> TICKETRY_T3_LIVE_PORT=47337 \
//! TICKETRY_G1_HOOK=<target>/debug/ticketry-hook TICKETRY_G1_PROVIDER=claude|codex \
//! TICKETRY_G1_EVIDENCE=<ndjson file> \
//!   cargo test -p ticketry --test chat_host_g1_live -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Launches go through `TerminalLaunchService::prepare_chat_ticket` and
//! `start_chat_ticket` into a [`ticketry_chat_host::ChatRunHost`] built with
//! the MCP runtime's authority; no product route is involved. Prompts are
//! trivial. Every check is recorded (see `evidence`); a check never reached
//! counts as failed. The sidecar is left running; stop it by its port.
//! `g1_gate` also needs `TICKETRY_G1_T3_BINARY` (the scratch `t3` its F2
//! kill verifies) and runs every check on one composed instance. A Codex
//! round restores `~/.codex/config.toml` when it ends, panics included
//! (`provider_home`); provider transcripts still land in the user's
//! `~/.claude/projects` and `~/.codex/sessions`.

mod common;

#[path = "chat_host_g1_live/evidence.rs"]
mod evidence;
#[path = "chat_host_g1_live/fixture.rs"]
mod fixture;
#[path = "chat_host_g1_live/harness.rs"]
mod harness;
#[path = "chat_host_g1_live/provider_home.rs"]
mod provider_home;
#[path = "chat_host_g1_live/round_one.rs"]
mod round_one;
#[path = "chat_host_g1_live/round_two.rs"]
mod round_two;
#[path = "chat_host_g1_live/sidecar_restart.rs"]
mod sidecar_restart;
#[path = "chat_host_g1_live/t3_client.rs"]
mod t3_client;
#[path = "chat_host_g1_live/transcript.rs"]
mod transcript;

use std::time::Duration;

use serde_json::json;

use evidence::{Evidence, Verdict};
use harness::{Harness, LiveSettings};
use provider_home::ConfigRestore;

const TURN: Duration = Duration::from_secs(240);

/// The checks that block G1 for each provider (LLD D-1).
const CLAUDE_BLOCKING: [&str; 7] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7"];
const CODEX_BLOCKING: [&str; 4] = ["F1", "F4", "F6", "F7"];

/// One ticket launch end to end: the thread is created in the worktree, the
/// bridge's handshake comes from that worktree, the first turn settles and
/// the first-turn check leaves the run live.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3, a provider sign-in and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn g1_smoke() {
    let Some(settings) = LiveSettings::from_environment() else {
        panic!("TICKETRY_T3_LIVE_* and TICKETRY_G1_* must be set for the G1 gate");
    };
    // Declared before the harness, so it restores after the harness drops.
    let _codex_config = ConfigRestore::for_provider(&settings.provider);
    let mut evidence = Evidence::new(&settings.provider);
    let mut harness = Harness::start(settings).await;
    let ticket = fixture::TICKETS[0].clone();
    let run = harness
        .launch(
            &ticket,
            "Call the mcp_ping tool of this run's Ticketry server once, then reply with \
             the single word DONE. Do not call any other tool.",
        )
        .await;
    let thread = harness.wait_thread(&run.agent_run_id).await;
    let transcript = transcript::wait_settled(&harness.t3, &thread, 1, TURN).await;
    // The watcher's first-turn check runs after the cursor passes the run.
    tokio::time::sleep(Duration::from_secs(8)).await;
    let id = run.agent_run_id.as_str();
    let cwd = harness
        .text("SELECT mcp_handshake_cwd FROM agent_runs WHERE id = ?", id)
        .await;
    let attention = harness
        .text("SELECT attention_reason FROM agent_runs WHERE id = ?", id)
        .await;
    let ended = harness
        .text("SELECT ended_at FROM agent_runs WHERE id = ?", id)
        .await;
    let server = harness.server_of(id).await;
    let worktree = run.worktree.display().to_string();
    let passed = cwd.as_deref() == Some(worktree.as_str())
        && transcript.settled(1)
        && attention.is_none()
        && ended.is_none()
        && server
            .as_deref()
            .is_some_and(|name| !transcript.through(name).is_empty());
    evidence.check(
        "smoke",
        passed,
        json!({"handshake_cwd_is_worktree": cwd.as_deref() == Some(worktree.as_str()),
               "handshake_cwd": cwd, "worktree": worktree, "runs": transcript.run_statuses(),
               "tools": transcript.tool_names(), "server": server,
               "attention_reason": attention, "ended": ended.is_some()}),
    );
    harness.stop_without_cleanup(id).await;
    let cleanup = harness.confirm_cleanup(id).await;
    evidence.record(
        "smoke-cleanup",
        Verdict::Recorded,
        json!({"cleanup": format!("{cleanup:?}")}),
    );
    harness.shutdown().await;
    eprintln!("{}", evidence.summary());
    assert!(passed, "the G1 smoke launch did not complete");
}

/// The whole gate for one provider, in order: round one (F1, F4, F6, F7 and
/// the child probe), then F2 with launch C, S-1, F5 on B, F3 on A and S-2.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3, a provider sign-in and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn g1_gate() {
    let Some(settings) = LiveSettings::from_environment() else {
        panic!("TICKETRY_T3_LIVE_* and TICKETRY_G1_* must be set for the G1 gate");
    };
    let blocking: &[&str] = if settings.provider == "codex" {
        &CODEX_BLOCKING
    } else {
        &CLAUDE_BLOCKING
    };
    // Declared before the harness, so it restores after the harness drops.
    let _codex_config = ConfigRestore::for_provider(&settings.provider);
    let mut evidence = Evidence::new(&settings.provider);
    let mut harness = Harness::start(settings).await;
    let registered = round_one::register_global_ticketry(&harness).await;
    evidence.record(
        "F7-setup",
        Verdict::Recorded,
        json!({"registered": registered,
        "settings": harness.t3.server_names().await}),
    );

    let (a, b) = round_one::launch_pair(&mut harness).await;
    // The pin-upgrade script's 0C opens these two threads (D-49).
    evidence.record(
        "launch-pair",
        Verdict::Recorded,
        json!({"threads": [a.thread, b.thread]}),
    );
    round_one::record_tool_shape(&mut evidence, &a);
    round_one::g1_codex_worktree(&harness, &mut evidence, [&a, &b]).await;
    round_one::g1_isolation(&harness, &mut evidence, &a, &b).await;
    round_one::g1_transition(&harness, &mut evidence, [&a, &b]).await;
    round_one::g1_global_present(&harness, &mut evidence, [&a, &b]).await;
    round_one::g1_child_family(&harness, &mut evidence, &a).await;

    let c = round_two::g1_restart(&mut harness, &mut evidence, &a).await;
    if let Some(c) = &c {
        round_two::g1_security_claim(&harness, &mut evidence, &b, c).await;
    }
    round_two::g1_ended_write(&mut harness, &mut evidence, &b).await;
    round_two::g1_terminate(&harness, &mut evidence, &a).await;
    if let Some(c) = &c {
        round_two::g1_security_server_update(&harness, &mut evidence, c).await;
        harness.stop_without_cleanup(&c.run.agent_run_id).await;
        let cleanup = harness.confirm_cleanup(&c.run.agent_run_id).await;
        evidence.record(
            "C-cleanup",
            Verdict::Recorded,
            json!({"cleanup": format!("{cleanup:?}")}),
        );
    }
    let removed = harness.t3.patch_servers(json!({"ticketry": null})).await;
    evidence.record(
        "teardown",
        Verdict::Recorded,
        json!({"global_ticketry_removed": removed,
        "settings": harness.t3.server_names().await}),
    );
    harness.shutdown().await;
    eprintln!("{}", evidence.summary());
    let failures = evidence.blocking_failures(blocking);
    assert!(
        failures.is_empty(),
        "G1 blocking checks not passed: {failures:?}"
    );
}

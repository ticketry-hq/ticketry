//! The restart rule live: T3's restart recovery puts a turn it found in
//! flight back as `queued` with `queueHeld: true`, and a held queued turn
//! that never started counts as stopped, so the cleanup confirms.

use serde_json::{json, Value};
use ticketry_chat_host::ChatHostStatus;

use super::fixture::TICKETS;
use super::harness::{Harness, LiveSettings};
use super::{launch_chat, report, sidecar};

/// Each run's status, whether its queue is held and whether it started (no
/// ids, no text).
fn run_facts(value: &Value) -> Vec<Value> {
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
        .into_iter()
        .flatten()
        .map(|run| {
            json!({"status": run["status"], "queueHeld": run["queueHeld"],
                   "started": !run["startedAt"].is_null()})
        })
        .collect()
}

fn held_and_unstarted(run: &Value) -> bool {
    run["status"] == "queued" && run["queueHeld"] == true && run["started"] == false
}

/// The sidecar is SIGKILLed as soon as T3 accepts the launch, while the
/// turn may not have run; Stop is pressed while the host is down.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the pinned t3 and TICKETRY_T3_LIVE_* / TICKETRY_G1_*"]
async fn held_queued_turn_after_sidecar_kill_confirms() {
    let case = "held_queued_turn_after_sidecar_kill_confirms";
    let mut harness = Harness::start(LiveSettings::from_environment()).await;
    // Nothing but this case's own call confirms the cleanup.
    harness.stop_watcher().await;
    let (previous, thread) = launch_chat(&mut harness, &TICKETS[2]).await;
    let at_kill = run_facts(&harness.t3.thread(&thread).await);
    let killed = sidecar::kill_scratch_sidecar(&harness.settings);
    let left = sidecar::wait_status(&harness.supervisor, |status| {
        *status != ChatHostStatus::Ready
    })
    .await
    .is_some();
    ticketry_runs::end_chat_run(
        &harness.database,
        &previous,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .expect("a person's Stop");
    sidecar::wait_ready(&harness.supervisor).await;
    let after_restart = run_facts(&harness.t3.thread(&thread).await);
    let held = after_restart.iter().any(held_and_unstarted);
    let confirmed = harness.end_and_confirm(&previous).await;
    let cleanup = harness.cleanup_state(&previous).await;
    report(
        case,
        json!({"runs_at_kill": at_kill, "sidecar_killed": killed.is_ok(), "host_left_ready": left,
               "runs_after_restart": after_restart, "held_unstarted_turn": held,
               "end_and_confirm": confirmed, "cleanup": cleanup}),
    );
    harness.shutdown().await;
    assert!(killed.is_ok() && left, "the outage did not happen");
    assert_eq!(confirmed, "Ok(())");
    assert_eq!(cleanup.as_deref(), Some("confirmed"));
}

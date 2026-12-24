//! Startup reopens a Rust-owned campaign ledger and checks each live claim
//! against the runtime its run is hosted on. A terminal-hosted run's runtime is
//! its Terminal Session; a chat-hosted (`t3_thread`) run's runtime is its T3
//! thread and never has a Terminal Session, so a live chat child claimed by a
//! Graph Run must not stop the app starting.

mod common;

use std::path::Path;

use common::execution_legacy_fixture as fixture;
use ticketry_agent_execution::{adopt_execution, preflight_execution, SourceClassification};

const CLAIM_EFFECT: &str = "00000000000000000000000000089399";

/// A Rust-owned store whose one campaign claim has an applied Launch Effect on
/// `host` and an ended run, as every startup after the first reopens it.
async fn owned_claim_store(host: &str) -> tempfile::TempDir {
    let directory = tempfile::tempdir().expect("create owned Execution fixture");
    fixture::provision_current(directory.path()).await;
    ticketry_runs::adopt(directory.path())
        .await
        .expect("adopt Runs before campaign claims");
    ticketry_terminal::adopt_terminal_persistence(directory.path())
        .await
        .expect("adopt Terminal before campaign claims");
    // A Launch Effect's host is immutable, so it is written with its host.
    fixture::mutate(
        directory.path(),
        &format!(
            "INSERT INTO runs_launch_effects \
                 (effect_id, agent_run_id, request_id, project_id, issue_id, scope, provider, \
                  target_kind, target_id, state, applied_at, host) \
             VALUES ('{CLAIM_EFFECT}', '{run}', 'request-claim-runtime', '{project}', '{child}', \
                 'task', 'codex', 'automation', '{child}', 'applied', CURRENT_TIMESTAMP, '{host}');",
            run = fixture::CLAIMED_AGENT_RUN,
            project = fixture::PROJECT,
            child = fixture::CLAIMED_CHILD,
        ),
    )
    .await;
    adopt_execution(directory.path())
        .await
        .expect("an ended campaign claim adopts");
    directory
}

/// Make the claimed run a live chat run, as the chat host leaves it after
/// a failed turn: no Terminal Session, only its T3 environment and thread.
fn live_chat_run() -> String {
    format!(
        "UPDATE agent_runs SET ended_at=NULL, status='running', lifecycle_state='error', \
         host='t3_thread', t3_environment_id='environment-893', t3_thread_id='thread-893' \
         WHERE id='{}';",
        fixture::CLAIMED_AGENT_RUN
    )
}

fn open_session(task: &str, terminated_at: Option<&str>) -> String {
    format!(
        "INSERT INTO agent_terminal_sessions \
             (agent_run_id, tmux_session_name, task_id, module_id, project_id, created_at, \
              scope, runtime_namespace, terminated_at) \
         VALUES ('{run}', 'pt-{run}', '{task}', '{module}', '{project}', \
             '2026-08-19 17:30:00', 'task', 'tmux-adoption', {terminated});",
        run = fixture::CLAIMED_AGENT_RUN,
        module = fixture::MODULE,
        project = fixture::PROJECT,
        terminated = terminated_at.map_or("NULL".to_owned(), |at| format!("'{at}'")),
    )
}

fn live_terminal_run() -> String {
    format!(
        "UPDATE agent_runs SET ended_at=NULL WHERE id='{}';",
        fixture::CLAIMED_AGENT_RUN
    )
}

async fn reopen_refusal(directory: &Path, label: &str) -> String {
    match ticketry_agent_execution::ensure_adopted(directory).await {
        Ok(()) => panic!("startup must refuse ambiguous runtime evidence: {label}"),
        Err(error) => error.to_string(),
    }
}

#[tokio::test]
async fn a_live_chat_hosted_claim_reopens_without_a_terminal_session() {
    let directory = owned_claim_store("t3_thread").await;
    fixture::mutate(directory.path(), &live_chat_run()).await;

    ticketry_agent_execution::ensure_adopted(directory.path())
        .await
        .expect("a live chat run's runtime is its T3 thread, not a Terminal Session");
    assert_eq!(
        preflight_execution(directory.path())
            .await
            .expect("a live chat claim passes preflight"),
        SourceClassification::RustOwned,
    );
}

#[tokio::test]
async fn chat_claims_require_a_matching_host_and_unambiguous_thread_binding() {
    for (label, host, mutation) in [
        (
            "missing thread",
            "t3_thread",
            "UPDATE agent_runs SET t3_thread_id=NULL",
        ),
        (
            "empty environment",
            "t3_thread",
            "UPDATE agent_runs SET t3_environment_id=' '",
        ),
        ("different launch host", "terminal", ""),
        (
            "conflicting session",
            "t3_thread",
            &open_session(fixture::CLAIMED_CHILD, None),
        ),
    ] {
        let directory = owned_claim_store(host).await;
        fixture::mutate(directory.path(), &format!("{}{mutation}", live_chat_run())).await;
        assert_eq!(
            reopen_refusal(directory.path(), label).await,
            "semantically invalid ambiguous active launch: 1 row(s)",
            "{label}",
        );
    }
}

/// A live terminal run's
/// claim still needs one live Terminal Session for the same child. (With no
/// live claim at all, startup skips the runtime-evidence check, so an ended
/// claim is not exercised here.)
#[tokio::test]
async fn terminal_hosted_claims_still_need_one_live_session_for_the_same_child() {
    let live_without_session = live_terminal_run();
    let live_with_terminated_session = format!(
        "{}{}",
        live_terminal_run(),
        open_session(fixture::CLAIMED_CHILD, Some("2026-08-19 17:45:00"))
    );
    let live_with_other_work = format!(
        "{}{}",
        live_terminal_run(),
        open_session(fixture::SERIAL_ROOT, None)
    );
    for (label, mutation) in [
        ("live run without a session", live_without_session),
        (
            "live run whose session terminated",
            live_with_terminated_session,
        ),
        (
            "live run whose session names other work",
            live_with_other_work,
        ),
    ] {
        let directory = owned_claim_store("terminal").await;
        fixture::mutate(directory.path(), &mutation).await;
        assert_eq!(
            reopen_refusal(directory.path(), label).await,
            "semantically invalid ambiguous active launch: 1 row(s)",
            "{label}",
        );
    }
}

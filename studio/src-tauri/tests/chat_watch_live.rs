//! Opt-in: the chat watcher and `update_agent_run` End against the real
//! pinned `t3@0.1.14`. CI never runs it.
//!
//! ```text
//! TICKETRY_T3_LIVE_EXECUTABLE=<guarded wrapper> \
//! TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> TICKETRY_T3_LIVE_PORT=<port> \
//!   cargo test -p ticketry --test chat_watch_live -- --ignored --nocapture
//! ```
//!
//! Two Claude chats with a trivial prompt. The first must read working, then
//! turn_complete, through the watcher alone. The second is ended through
//! `update_agent_run(input: {end: true})` right after its launch settles; the
//! watcher's next live poll must interrupt its T3 turn, and a live-poll retry
//! (2, 4, 8 s) or the 60 s tick confirms the cleanup, so the wait is 60 s. The test prints only states, never ids or credentials. The
//! sidecar is left running; stop it by hand.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::terminal_lifecycle_harness::{TerminalLifecycleHarness, MODULE_ID, PROJECT_ID};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_chat_host::{
    ChatHostConfig, ChatHostStatus, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime,
};

const PROMPT: &str = "reply with the word ok";

fn live_config() -> Option<ChatHostConfig> {
    let executable = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_EXECUTABLE")?);
    let data_dir = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_DATA_DIR")?);
    let port = std::env::var("TICKETRY_T3_LIVE_PORT").ok()?.parse().ok()?;
    assert!(
        !data_dir.to_string_lossy().contains("/.t3"),
        "never point the live test at a real T3 home"
    );
    Some(ChatHostConfig::new(executable, port, &data_dir).unwrap())
}

async fn text(database: &DatabaseConnection, sql: String) -> Option<String> {
    database
        .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql))
        .await
        .unwrap()
        .and_then(|row| row.try_get_by_index::<Option<String>>(0).unwrap())
}

async fn create(harness: &TerminalLifecycleHarness) -> String {
    let response = harness
        .graphql(
            "mutation Create($input: AgentRunCreateInput!) {
               run: agent_run_create(input: $input) { id host }
             }",
            json!({"input": {
                "clientRequestId": format!("live-{}", uuid::Uuid::new_v4().simple()),
                "projectId": PROJECT_ID,
                "moduleId": MODULE_ID,
                "provider": "claude",
                "prompt": PROMPT,
            }}),
        )
        .await;
    assert_eq!(response["errors"], Value::Null, "{response}");
    assert_eq!(response["data"]["run"]["host"], "t3_thread");
    response["data"]["run"]["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Claude sign-in; set TICKETRY_T3_LIVE_*"]
async fn the_watcher_follows_a_turn_and_end_stops_an_active_one() {
    let Some(config) = live_config() else {
        eprintln!("TICKETRY_T3_LIVE_* not set; skipped");
        return;
    };
    let harness = TerminalLifecycleHarness::start().await;
    ticketry_settings::publish_readiness(
        harness.data_directory(),
        &ticketry_settings::Slice2Readiness::complete(),
    )
    .unwrap();
    let database = harness.database().await;
    database
        .execute_unprepared(
            r#"UPDATE worktracker_provider SET activated = 1 WHERE slug = 'claude';
               DELETE FROM app_settings WHERE scope = 'host' AND "key" = 'provider_catalog';
               INSERT INTO app_settings VALUES ('host', 'provider_catalog',
                 '{"global_default":{"provider":"claude","model":"claude-haiku-5-5"}}',
                 CURRENT_TIMESTAMP);"#,
        )
        .await
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let folder_path = folder.path().canonicalize().unwrap();
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(MODULE_ID, folder_path.to_str().unwrap())
        .await
        .unwrap();

    let supervisor = ChatHostSupervisor::start(config.with_run_store(database.clone()));
    let mut status = supervisor.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(90),
        status.wait_for(|s| *s == ChatHostStatus::Ready),
    )
    .await
    .expect("Ready")
    .unwrap();
    let host: Arc<ChatRunHost> = ChatRunHost::new(supervisor.clone(), database.clone(), None);
    harness.chat_host_slot().install(host.clone());
    let watcher = ChatWatcherRuntime::start(host.clone(), supervisor.subscribe_status());

    // 1. A trivial turn: working, then done, by the watcher alone.
    let first = create(&harness).await;
    let started = Instant::now();
    let mut seen: Vec<String> = Vec::new();
    while started.elapsed() < Duration::from_secs(150) {
        let state = text(
            &database,
            format!("SELECT lifecycle_state FROM agent_runs WHERE id = '{first}'"),
        )
        .await
        .unwrap_or_default();
        if seen.last() != Some(&state) {
            eprintln!("first run: {state} at {:?}", started.elapsed());
            seen.push(state.clone());
        }
        if state == "turn_complete" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(seen.iter().any(|s| s == "working"), "{seen:?}");
    assert_eq!(seen.last().map(String::as_str), Some("turn_complete"));
    assert_eq!(
        text(
            &database,
            format!("SELECT ended_at FROM agent_runs WHERE id = '{first}'")
        )
        .await,
        None,
        "a finished turn is not an end"
    );

    // 2. End right after the launch settles, while Claude is answering.
    let second = create(&harness).await;
    let ended = harness
        .graphql(
            "mutation End($id: String!) {
               run: update_agent_run(id: $id, input: {end: true}) { status lifecycleState }
             }",
            json!({"id": second}),
        )
        .await;
    assert_eq!(ended["errors"], Value::Null, "{ended}");
    eprintln!("End answered {}", ended["data"]["run"]);
    assert_eq!(ended["data"]["run"]["status"], "terminated");

    let started = Instant::now();
    let mut cleanup = None;
    while started.elapsed() < Duration::from_secs(60) {
        cleanup = text(
            &database,
            format!("SELECT state FROM t3_cleanup_journal WHERE agent_run_id = '{second}'"),
        )
        .await;
        if cleanup.as_deref() == Some("confirmed") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    // Cleanup interrupts only a T3 run that is still active, journaling the
    // command; "confirmed" means T3 then reported no active run.
    let interrupts = text(
        &database,
        format!(
            "SELECT COUNT(*) || ':' || COALESCE(MIN(state), '-') FROM t3_thread_commands
             WHERE agent_run_id = '{second}' AND kind = 'interrupt_run'"
        ),
    )
    .await;
    eprintln!(
        "cleanup {cleanup:?} after {:?}; interrupt commands {interrupts:?}",
        started.elapsed()
    );
    assert_eq!(cleanup.as_deref(), Some("confirmed"));
    assert!(
        interrupts.as_deref().is_some_and(|i| !i.starts_with("0:")),
        "End found no active turn to stop: {interrupts:?}"
    );
    watcher.shutdown().await;
    supervisor.shutdown().await;
}

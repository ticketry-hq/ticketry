//! Opt-in: one chat launch through `agent_run_create` against the real pinned
//! `t3@0.1.14`. CI never runs it.
//!
//! ```text
//! TICKETRY_T3_LIVE_EXECUTABLE=<guarded wrapper> \
//! TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> TICKETRY_T3_LIVE_PORT=<port> \
//!   cargo test -p ticketry --test agent_run_create_live -- --ignored --nocapture
//! ```
//!
//! The launch uses Claude with a trivial prompt. The test prints only the
//! thread id's shape. The sidecar is left running; stop it by hand.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::terminal_lifecycle_harness::{TerminalLifecycleHarness, MODULE_ID, PROJECT_ID};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_chat_host::{ChatHostConfig, ChatHostStatus, ChatHostSupervisor, ChatRunHost};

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

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Claude sign-in; set TICKETRY_T3_LIVE_*"]
async fn agent_run_create_launches_a_claude_chat_on_the_pinned_t3() {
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
    harness.chat_host_slot().install(host);

    let response = harness
        .graphql(
            "mutation Create($input: AgentRunCreateInput!) {
               run: agent_run_create(input: $input) { id host agent status launchState }
             }",
            json!({"input": {
                "clientRequestId": format!("live-{}", uuid::Uuid::new_v4().simple()),
                "projectId": PROJECT_ID,
                "moduleId": MODULE_ID,
                "provider": "claude",
                "prompt": "reply with the word ok",
            }}),
        )
        .await;
    assert_eq!(response["errors"], Value::Null, "{response}");
    let run = &response["data"]["run"];
    eprintln!(
        "run host={} agent={} status={} launchState={}",
        run["host"], run["agent"], run["status"], run["launchState"]
    );
    let id = run["id"].as_str().unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!(
                "SELECT r.t3_thread_id, e.state FROM agent_runs r
                 JOIN runs_launch_effects e ON e.agent_run_id = r.id WHERE r.id = '{id}'"
            ),
        ))
        .await
        .unwrap()
        .unwrap();
    let thread: String = row.try_get_by_index(0).unwrap();
    let effect: String = row.try_get_by_index(1).unwrap();
    let shape: String = thread
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { 'x' } else { c })
        .collect();
    eprintln!("thread id shape: {shape}; launch effect: {effect}");
    assert_eq!(effect, "applied");
    // Leave the turn time to finish before the supervisor stops watching.
    tokio::time::sleep(Duration::from_secs(45)).await;
    supervisor.shutdown().await;
}

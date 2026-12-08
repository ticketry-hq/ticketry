//! Plan D17 (overhaul-943): a mode change raises the switch flag the
//! installed chat host follows; live chat work refuses a mode change, a
//! Disconnect and a Connect to another server; no answer carries a secret.

use std::path::Path;

use sea_orm::{ConnectionTrait, Database};
use ticketry_chat_host::{ChatHostConfig, ChatHostSupervisor, ServerMode};
use ticketry_launch::{ChatHostSlot, RunHostError};

use super::*;
use crate::desktop::chat_launch_runtime::install_chat_launches;

/// Stands in for the saved sign-in; it must never reach an answer.
const SENTINEL_SIGN_IN: &str = "sentinel-sign-in-6f1d";

async fn store() -> (tempfile::TempDir, DatabaseConnection) {
    let directory = tempfile::tempdir().unwrap();
    let database = Database::connect(format!(
        "sqlite:{}?mode=rwc",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE agent_runs (
                 id TEXT PRIMARY KEY, ended_at TEXT,
                 host TEXT NOT NULL DEFAULT 'terminal', t3_environment_id TEXT);
             CREATE TABLE runs_launch_effects (agent_run_id TEXT NOT NULL, state TEXT NOT NULL);
             CREATE TABLE t3_cleanup_journal (agent_run_id TEXT NOT NULL, state TEXT NOT NULL);",
        )
        .await
        .unwrap();
    (directory, database)
}

async fn live_chat_run(database: &DatabaseConnection, environment: &str) {
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, host, t3_environment_id)
             VALUES ('live', 't3_thread', '{environment}')"
        ))
        .await
        .unwrap();
}

/// Writes the attached record as the chat host saves it.
fn save_sign_in(data_dir: &Path, environment: &str) {
    let folder = data_dir.join("chat-host");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("attached-server.json"),
        serde_json::json!({
            "origin": "http://127.0.0.1:47341",
            "environmentId": environment,
            "bearer": SENTINEL_SIGN_IN,
            "scopes": [],
            "expiresAt": "2027-01-08T00:00:00Z",
            "serverVersion": "0.1.14",
            "protocol": 1,
            "connectedAt": "2026-12-09T00:00:00Z",
        })
        .to_string(),
    )
    .unwrap();
}

fn scene(data_dir: &Path, database: DatabaseConnection, mode: LaunchMode) -> ServerScene {
    ServerScene {
        data_dir: data_dir.to_path_buf(),
        launch: LaunchChoice {
            mode,
            overridden_by: None,
        },
        switch: SwitchPending::new(),
        attached: None,
        supervisor: None,
        database: Some(database),
    }
}

fn refused(answer: &ServerAnswer) -> &'static str {
    match answer {
        ServerAnswer::Refused(refusal) => refusal.refused,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// [overhaul-943] Leaving this launch's mode raises the flag the installed host follows,
/// so new chats are refused until restart; switching back clears it.
#[tokio::test]
async fn overhaul_943_leaving_the_launch_mode_holds_new_chats_and_returning_releases_them() {
    let data = tempfile::tempdir().unwrap();
    let (_db_dir, database) = store().await;
    let scene = scene(data.path(), database.clone(), LaunchMode::BuiltIn);
    let config = ChatHostConfig::new("/usr/bin/false".into(), 47398, data.path()).unwrap();
    let supervisor = ChatHostSupervisor::start(config);
    let slot = ChatHostSlot::new();
    let watcher =
        install_chat_launches(&supervisor, &slot, database, None, scene.switch.clone()).unwrap();
    let host = slot.host().unwrap();
    assert!(!host.switching_servers());

    let answer = scene.set_mode(ServerMode::Attached).await;
    let ServerAnswer::State(state) = answer else {
        panic!("expected the state, got {answer:?}");
    };
    assert_eq!(state.saved_mode, ServerMode::Attached);
    assert_eq!(state.launch_mode, LaunchMode::BuiltIn);
    assert!(host.switching_servers());
    assert!(!slot.accepts_ticket_launches());
    assert_eq!(slot.ready_for_new_chat().err(), Some(RunHostError::Unavailable));

    assert!(matches!(
        scene.set_mode(ServerMode::BuiltIn).await,
        ServerAnswer::State(_)
    ));
    assert!(!host.switching_servers());
    assert_eq!(read_server_mode(data.path()), ServerMode::BuiltIn);
    watcher.shutdown().await;
    supervisor.shutdown().await;
}

/// A live chat run refuses a mode change and a Disconnect, and nothing is
/// written; returning to this launch's mode is still allowed.
#[tokio::test]
async fn overhaul_943_a_live_chat_run_refuses_switching_and_disconnecting() {
    let data = tempfile::tempdir().unwrap();
    let (_db_dir, database) = store().await;
    live_chat_run(&database, "env-mine").await;
    save_sign_in(data.path(), "env-mine");
    write_server_mode(data.path(), ServerMode::Attached).unwrap();
    let scene = scene(data.path(), database, LaunchMode::Attached);

    let answer = scene.set_mode(ServerMode::BuiltIn).await;
    assert_eq!(refused(&answer), "workBlocks");
    assert_eq!(
        serde_json::to_value(&answer).unwrap()["blocking"],
        serde_json::json!({"liveRuns": 1, "pendingCleanups": 0})
    );
    assert_eq!(read_server_mode(data.path()), ServerMode::Attached, "nothing saved");
    assert!(!scene.switch.is_set());

    assert_eq!(refused(&scene.disconnect().await), "workBlocks");
    assert!(saved_connection(data.path()).is_some(), "the sign-in is kept");

    write_server_mode(data.path(), ServerMode::BuiltIn).unwrap();
    scene.switch.set(true);
    assert!(matches!(
        scene.set_mode(ServerMode::Attached).await,
        ServerAnswer::State(_)
    ));
    assert!(!scene.switch.is_set(), "returning to the launch mode is never refused");
}

/// Connect refuses another server while the saved one's work blocks, before
/// the code is exchanged; the same server, or none saved, is admitted.
#[tokio::test]
async fn overhaul_943_connect_admits_another_server_only_when_the_saved_one_is_idle() {
    let data = tempfile::tempdir().unwrap();
    let (_db_dir, database) = store().await;
    live_chat_run(&database, "env-mine").await;
    let scene = scene(data.path(), database, LaunchMode::Attached);

    assert_eq!(
        scene.admit_server(Some("env-mine"), "env-other").await,
        Err(BlockingWork {
            live_runs: 1,
            pending_cleanups: 0
        })
    );
    assert_eq!(scene.admit_server(Some("env-mine"), "env-mine").await, Ok(()));
    assert_eq!(scene.admit_server(None, "env-other").await, Ok(()));
    assert_eq!(scene.admit_server(Some("env-idle"), "env-other").await, Ok(()));

    assert_eq!(
        refused(&scene.connect("not a link").await),
        "notAPairingLink"
    );
}

/// No answer the page receives, state or refusal, carries the sign-in.
#[tokio::test]
async fn no_answer_carries_the_saved_sign_in() {
    let data = tempfile::tempdir().unwrap();
    let (_db_dir, database) = store().await;
    save_sign_in(data.path(), "env-mine");
    let idle = scene(data.path(), database.clone(), LaunchMode::Attached);
    let state = idle.read().await;
    assert_eq!(
        state.connection.as_ref().map(|c| c.server_version.as_str()),
        Some("0.1.14")
    );
    let mut answers = vec![
        serde_json::to_string(&ServerAnswer::State(state)).unwrap(),
        serde_json::to_string(&idle.connect("http://127.0.0.1:1/").await).unwrap(),
    ];
    live_chat_run(&database, "env-mine").await;
    answers.push(serde_json::to_string(&idle.set_mode(ServerMode::BuiltIn).await).unwrap());
    answers.push(serde_json::to_string(&idle.disconnect().await).unwrap());
    database
        .execute_unprepared("DELETE FROM agent_runs")
        .await
        .unwrap();
    answers.push(serde_json::to_string(&idle.disconnect().await).unwrap());
    for answer in &answers {
        assert!(!answer.contains(SENTINEL_SIGN_IN), "{answer}");
        assert!(!answer.contains("bearer"), "{answer}");
    }
    assert!(answers.last().unwrap().contains("\"removedRunServers\":false"));
    assert!(saved_connection(data.path()).is_none());
}

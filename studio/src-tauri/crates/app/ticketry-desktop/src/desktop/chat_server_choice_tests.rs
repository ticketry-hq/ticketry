//! Defaults and disconnect operate on independent attached records.

use std::path::Path;

use sea_orm::{ConnectionTrait, Database};

use super::*;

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

fn save_legacy_sign_in(data_dir: &Path, environment: &str) {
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
    assert!(
        saved_connections(data_dir)
            .iter()
            .any(|connection| connection.environment_id == environment)
    );
}

fn scene(data_dir: &Path, database: DatabaseConnection) -> ServerScene {
    ServerScene {
        data_dir: data_dir.to_owned(),
        launch: LaunchChoice::default(),
        attached: BTreeMap::new(),
        router: Some(EnvironmentRouter::new(database.clone())),
        supervisor: None,
        database: Some(database),
    }
}

#[tokio::test]
async fn settings_includes_both_device_kinds_even_before_connecting() {
    let (directory, database) = store().await;
    let value = scene(directory.path(), database).read().await;
    assert_eq!(value.environments.len(), 2);
    assert_eq!(value.environments[0].kind, ServerMode::BuiltIn);
    assert_eq!(value.environments[1].kind, ServerMode::Attached);
    assert!(value.environments[1].connection.is_none());
}

#[tokio::test]
async fn first_sign_in_supplies_the_default_used_by_board_sharing() {
    let (directory, database) = store().await;
    let scene = scene(directory.path(), database);
    assert_eq!(scene.default_chat_device().1.mode, ServerMode::BuiltIn);

    save_legacy_sign_in(directory.path(), "env-personal");
    assert!(read_chat_device_default(directory.path()).is_none());

    let (_, default) = scene.default_chat_device();
    let settings = scene.read().await;
    assert_eq!(default.mode, ServerMode::Attached);
    assert_eq!(default.environment_id.as_deref(), Some("env-personal"));
    assert_eq!(settings.default_chat_device, default.mode);
    assert_eq!(settings.default_environment_id, default.environment_id);
    assert_eq!(settings.saved_mode, ServerMode::BuiltIn);

    scene.remember_initial_attached_default().unwrap();
    save_legacy_sign_in(directory.path(), "env-later");
    scene.remember_initial_attached_default().unwrap();
    assert_eq!(read_chat_device_default(directory.path()), Some(default));

    let ServerAnswer::State(_) = scene.set_mode(ServerMode::BuiltIn, None).await else {
        panic!("the user can explicitly choose the built-in device");
    };
    let (_, default) = scene.default_chat_device();
    assert_eq!(default.mode, ServerMode::BuiltIn);
    assert_eq!(default.environment_id, None);
}

#[tokio::test]
// [overhaul-943]
async fn changing_the_default_is_immediate_and_disconnect_counts_only_its_environment() {
    let (directory, database) = store().await;
    database.execute_unprepared(
        "INSERT INTO agent_runs (id,host,t3_environment_id) VALUES ('live','t3_thread','env-busy')",
    ).await.unwrap();
    save_legacy_sign_in(directory.path(), "env-busy");
    save_legacy_sign_in(directory.path(), "env-idle");
    let scene = scene(directory.path(), database);

    let ServerAnswer::State(state) = scene.set_mode(ServerMode::Attached, Some("env-busy")).await
    else {
        panic!("live work does not block changing the default");
    };
    assert_eq!(state.launch_mode, LaunchMode::Attached);
    assert_eq!(state.default_environment_id.as_deref(), Some("env-busy"));
    assert_eq!(state.environments.len(), 3);
    assert_eq!(state.blocking.live_runs, 1);
    assert!(matches!(
        scene.disconnect(Some("env-busy")).await,
        ServerAnswer::Refused(ServerRefusal {
            refused: "workBlocks",
            ..
        })
    ));

    let disconnected = scene.disconnect(Some("env-idle")).await;
    assert!(matches!(&disconnected, ServerAnswer::Disconnected { .. }));
    let saved = saved_connections(directory.path());
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].environment_id, "env-busy");
    let public = serde_json::to_string(&disconnected).unwrap();
    assert!(!public.contains(SENTINEL_SIGN_IN));
    assert!(!public.contains("bearer"));
}

#[tokio::test]
async fn a_development_override_reports_the_same_effective_default_as_routing() {
    let (directory, database) = store().await;
    save_legacy_sign_in(directory.path(), "env-personal");
    let mut scene = scene(directory.path(), database);
    scene.launch = LaunchChoice {
        mode: LaunchMode::BuiltIn,
        overridden_by: Some("TICKETRY_T3_EXECUTABLE"),
    };
    scene.remember_initial_attached_default().unwrap();
    assert!(read_chat_device_default(directory.path()).is_none());
    let ServerAnswer::State(state) = scene
        .set_mode(ServerMode::Attached, Some("env-personal"))
        .await
    else {
        panic!("the saved preference is still writable");
    };
    assert_eq!(state.saved_mode, ServerMode::Attached);
    assert_eq!(state.default_chat_device, ServerMode::BuiltIn);
    assert_eq!(state.default_environment_id, None);
}

#[tokio::test]
async fn a_saved_alias_of_the_builtin_environment_cannot_be_disconnected() {
    let (directory, database) = store().await;
    let userdata = directory.path().join("chat-host/t3-home/userdata");
    std::fs::create_dir_all(&userdata).unwrap();
    std::fs::write(userdata.join("environment-id"), "env-reserved").unwrap();
    save_legacy_sign_in(directory.path(), "env-reserved");
    let scene = scene(directory.path(), database);

    let state = scene.read().await;
    assert_eq!(
        state.environments[0].environment_id.as_deref(),
        Some("env-reserved")
    );
    assert_eq!(state.environments[1].environment_id, None);
    assert!(scene.connection(Some("env-reserved")).is_none());
    assert!(matches!(
        scene.disconnect(Some("env-reserved")).await,
        ServerAnswer::Refused(ServerRefusal {
            refused: "notConnected",
            ..
        })
    ));
}

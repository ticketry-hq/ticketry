//! A launch records where its run lives: on the effect and the run alike, as
//! part of the immutable intent, and per host for recovery.

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices};

fn request(seed: &str, host: RunHostKind) -> PrepareLaunchRequest {
    PrepareLaunchRequest {
        intent: LaunchIntent {
            effect_id: format!("effect-{seed}"),
            agent_run_id: format!("run-{seed}"),
            automation_attempt_id: None,
            request_id: format!("request-{seed}"),
            project_id: fixture::PROJECT.into(),
            issue_id: fixture::TASK.into(),
            scope: "task".into(),
            provider: Some("codex".into()),
            target_kind: "task".into(),
            target_id: fixture::TASK.into(),
            policy_reference: None,
            host,
        },
        snapshot: RunSnapshot::default(),
    }
}

async fn host_of(database: &DatabaseConnection, table: &str, column: &str, id: &str) -> String {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("SELECT host FROM {table} WHERE {column} = '{id}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "host")
        .unwrap()
}

#[tokio::test]
async fn launch_preparation_writes_the_host_on_the_run_and_the_effect() {
    let (_directory, database) = fixture::open().await;
    let services = RunsServices::new(database.clone());

    let chat = services
        .effects()
        .prepare_launch(request("chat", RunHostKind::T3Thread))
        .await
        .unwrap();
    let terminal = services
        .effects()
        .prepare_launch(request("terminal", RunHostKind::Terminal))
        .await
        .unwrap();

    assert_eq!(chat.effect.host, "t3_thread");
    assert_eq!(terminal.effect.host, "terminal");
    assert_eq!(
        host_of(&database, "agent_runs", "id", "run-chat").await,
        "t3_thread"
    );
    assert_eq!(
        host_of(&database, "runs_launch_effects", "agent_run_id", "run-chat").await,
        "t3_thread"
    );
    assert_eq!(
        host_of(&database, "agent_runs", "id", "run-terminal").await,
        "terminal"
    );
}

#[tokio::test]
async fn intent_reuse_with_another_host_is_a_conflict() {
    let (_directory, database) = fixture::open().await;
    let services = RunsServices::new(database);
    services
        .effects()
        .prepare_launch(request("resent", RunHostKind::Terminal))
        .await
        .unwrap();

    let reused = services
        .effects()
        .prepare_launch(request("resent", RunHostKind::Terminal))
        .await
        .unwrap();
    let refused = services
        .effects()
        .prepare_launch(request("resent", RunHostKind::T3Thread))
        .await
        .unwrap_err();

    assert!(reused.reused);
    assert_eq!(refused.code_str(), "launch_conflict", "{refused:?}");
}

#[tokio::test]
async fn launch_scan_reads_only_the_due_effects_of_one_host() {
    let (_directory, database) = fixture::open().await;
    let services = RunsServices::new(database);
    for (seed, host) in [
        ("terminal-a", RunHostKind::Terminal),
        ("chat-a", RunHostKind::T3Thread),
        ("terminal-b", RunHostKind::Terminal),
    ] {
        services
            .effects()
            .prepare_launch(request(seed, host))
            .await
            .unwrap();
    }

    let runs = |effects: Vec<ticketry_runs::LaunchEffectRecord>| {
        let mut runs: Vec<String> = effects.into_iter().map(|e| e.agent_run_id).collect();
        runs.sort();
        runs
    };
    assert_eq!(
        runs(
            services
                .effects()
                .due_for_host(RunHostKind::Terminal, 10)
                .await
                .unwrap()
        ),
        ["run-terminal-a", "run-terminal-b"]
    );
    assert_eq!(
        runs(
            services
                .effects()
                .due_for_host(RunHostKind::T3Thread, 10)
                .await
                .unwrap()
        ),
        ["run-chat-a"]
    );
}

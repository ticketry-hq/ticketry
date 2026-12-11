//! A launch records where its run lives: on the effect and the run alike, as
//! part of the immutable intent, and per host for recovery.

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

use sea_orm::{
    ActiveModelTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, Schema, Set,
    Statement,
};
use ticketry_entities::{agent_run, stage_pipeline_run};
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices};

fn request(seed: &str, host: RunHostKind) -> PrepareLaunchRequest {
    PrepareLaunchRequest {
        intent: LaunchIntent {
            chat_environment_id: None,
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

#[tokio::test]
async fn a_persons_chat_between_pipeline_steps_is_added_and_its_role_survives_replay() {
    for status in ["running", "held"] {
        let (_directory, database) = fixture::open().await;
        database
            .execute_raw(
                DbBackend::Sqlite.build(
                    &Schema::new(DbBackend::Sqlite)
                        .create_table_from_entity(stage_pipeline_run::Entity),
                ),
            )
            .await
            .unwrap();
        let pipeline = stage_pipeline_run::ActiveModel {
            id: Set("pipeline".into()),
            decision_id: Set("own-decision".into()),
            issue_id: Set(fixture::TASK.into()),
            issue_type_id: Set("type".into()),
            state_id: Set("state".into()),
            workflow_revision: Set(1),
            agent_run_id: Set(None),
            worktree_id: Set(None),
            checkout_path: Set("/tmp".into()),
            launch_configuration: Set(
                serde_json::json!({"idempotency_key":"request-kickoff"}).to_string()
            ),
            pipeline_snapshot: Set("{}".into()),
            status: Set(status.into()),
            current_step_index: Set(1),
            held_reason: Set(None),
            created_at: Set("2026-12-10T00:00:00Z".into()),
            updated_at: Set("2026-12-10T00:00:00Z".into()),
        }
        .insert(&database)
        .await
        .unwrap();
        let services = RunsServices::new(database.clone());
        let added = request("during-check", RunHostKind::T3Thread);
        services
            .effects()
            .prepare_launch(added.clone())
            .await
            .unwrap();
        let read_role = async || {
            agent_run::Entity::find_by_id("run-during-check")
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .workflow_chat
        };
        assert!(
            !read_role().await,
            "an unfinished pipeline retains the Workflow role between agent steps"
        );

        // The pipeline's own kickoff remains a Workflow launch, even when a
        // person's independent request was admitted just before it.
        services
            .effects()
            .prepare_launch(request("kickoff", RunHostKind::Terminal))
            .await
            .unwrap();
        assert!(
            agent_run::Entity::find_by_id("run-kickoff")
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .workflow_chat
        );

        let mut pipeline: stage_pipeline_run::ActiveModel = pipeline.into();
        pipeline.status = Set("completed".into());
        pipeline.update(&database).await.unwrap();
        assert!(
            services
                .effects()
                .prepare_launch(added)
                .await
                .unwrap()
                .reused
        );
        assert!(!read_role().await, "a replay never promotes an Added chat");
    }
}

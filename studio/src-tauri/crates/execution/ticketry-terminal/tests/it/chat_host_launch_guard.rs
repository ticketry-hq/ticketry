//! The terminal launch recovery pass never acts on a chat-host launch.
//!
//! A `t3_thread` effect and its run belong to the chat host's own recovery.
//! The terminal pass must not observe, create, claim or count them, even when
//! terminal launch material exists for the effect.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use ticketry_launch::TerminalLaunchError;
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices};
use ticketry_terminal::{
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation,
};

use super::execution_legacy_fixture::{CLAIMED_CHILD, MODULE, PROJECT};

#[derive(Default)]
struct RecordingRuntime {
    touched: Mutex<Vec<String>>,
}

#[async_trait]
impl TerminalLaunchRuntime for RecordingRuntime {
    async fn observe(&self, agent_run_id: &str) -> TerminalRuntimeObservation {
        self.touched.lock().unwrap().push(agent_run_id.to_owned());
        TerminalRuntimeObservation::Missing
    }

    async fn materialize_and_create(
        &self,
        material: &ticketry_entities::launch_material::Model,
        _checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        self.touched
            .lock()
            .unwrap()
            .push(format!("create:{}", material.agent_run_id));
        Ok(())
    }
}

fn hyphenated(value: &str) -> String {
    uuid::Uuid::parse_str(value)
        .unwrap()
        .hyphenated()
        .to_string()
}

fn intent(seed: u128, host: RunHostKind) -> PrepareLaunchRequest {
    PrepareLaunchRequest {
        intent: LaunchIntent {
            chat_environment_id: None,
            effect_id: uuid::Uuid::from_u128(seed).hyphenated().to_string(),
            agent_run_id: format!("run-{seed}"),
            automation_attempt_id: None,
            request_id: format!("request-{seed}"),
            project_id: hyphenated(PROJECT),
            issue_id: hyphenated(CLAIMED_CHILD),
            scope: "task".to_owned(),
            provider: Some("codex".to_owned()),
            target_kind: "task".to_owned(),
            target_id: hyphenated(CLAIMED_CHILD),
            policy_reference: None,
            host,
        },
        snapshot: RunSnapshot::default(),
    }
}

async fn material(database: &sea_orm::DatabaseConnection, run: &str, host: &str) {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO terminal_launch_material
               (effect_id, agent_run_id, request_id, issue_id, project_id, module_id, task_id,
                provider, scope, working_directory_identity, host)
             SELECT effect_id, agent_run_id, request_id, issue_id, project_id, ?, issue_id,
                    provider, scope, 'module', ?
             FROM runs_launch_effects WHERE agent_run_id = ?",
            [MODULE.into(), host.into(), run.into()],
        ))
        .await
        .unwrap();
}

async fn effect(database: &sea_orm::DatabaseConnection, run: &str) -> (String, i32) {
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT state, attempt_count FROM runs_launch_effects WHERE agent_run_id = ?",
            [run.into()],
        ))
        .await
        .unwrap()
        .unwrap();
    (
        row.try_get("", "state").unwrap(),
        row.try_get("", "attempt_count").unwrap(),
    )
}

#[tokio::test]
async fn terminal_recovery_skips_chat_host_effects_and_material() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state.db");
    super::execution_legacy_fixture::provision_current(directory.path()).await;
    let fixture = Database::connect(format!("sqlite:{}?mode=rw", path.display()))
        .await
        .unwrap();
    fixture
        .execute_unprepared(
            "DELETE FROM launched_tasks; DELETE FROM graph_runs; \
             DELETE FROM launch_policy_effects; DELETE FROM agent_runs",
        )
        .await
        .unwrap();
    fixture.close().await.unwrap();
    ticketry_runs::adopt(directory.path()).await.unwrap();
    ticketry_terminal::adopt_terminal_persistence(directory.path())
        .await
        .unwrap();
    let database = Database::connect(format!("sqlite:{}?mode=rw", path.display()))
        .await
        .unwrap();
    let services = RunsServices::new(database.clone());
    for (seed, host) in [
        (2100, RunHostKind::Terminal),
        (2101, RunHostKind::T3Thread),
        (2102, RunHostKind::Terminal),
    ] {
        services
            .effects()
            .prepare_launch(intent(seed, host))
            .await
            .unwrap();
    }
    material(&database, "run-2100", "terminal").await;
    material(&database, "run-2101", "t3_thread").await;
    // A terminal effect whose material names the chat host is never executed
    // by the terminal pass either.
    material(&database, "run-2102", "t3_thread").await;

    let runtime = Arc::new(RecordingRuntime::default());
    let report = TerminalLaunchService::new(database.clone(), runtime.clone())
        .reconcile()
        .await
        .unwrap();

    let touched = runtime.touched.lock().unwrap().clone();
    assert!(
        touched.iter().all(|call| call.ends_with("run-2100")),
        "{touched:?}"
    );
    assert!(!touched.is_empty());
    assert_eq!(
        report.applied + report.deferred + report.settled_failures + report.cleanup_pending,
        1,
        "{report:?}"
    );
    assert_eq!(
        effect(&database, "run-2101").await,
        ("prepared".to_owned(), 0)
    );
    assert_eq!(
        effect(&database, "run-2102").await,
        ("prepared".to_owned(), 0)
    );
    let chat_due = services
        .effects()
        .due_for_host(RunHostKind::T3Thread, 10)
        .await
        .unwrap();
    assert_eq!(
        chat_due
            .iter()
            .map(|effect| effect.agent_run_id.as_str())
            .collect::<Vec<_>>(),
        ["run-2101"]
    );
}

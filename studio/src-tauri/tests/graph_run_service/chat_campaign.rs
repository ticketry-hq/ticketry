//! A Graph Run on the chat host (D-9, D-11): a campaign resolves its host
//! once, from the stored default while a chat host takes ticket launches,
//! and every child it launches, auto-advanced ones included, runs on that
//! host even after the default changes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseTransaction};
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

use super::*;

/// A chat host that takes ticket launches, records each start, and answers
/// standings as scripted (Live until told otherwise).
#[derive(Default)]
struct TakingHost {
    started: Mutex<Vec<String>>,
    standings: Mutex<HashMap<String, RunStanding>>,
}

#[async_trait]
impl LaunchPreparationParticipant for TakingHost {
    async fn prepare_in(
        &self,
        _: &DatabaseTransaction,
        _: &LaunchIntent,
        _: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for TakingHost {
    fn accepts_ticket_launches(&self) -> bool {
        true
    }
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.started.lock().unwrap().push(request.agent_run_id);
        Ok(())
    }
    async fn end_and_confirm(&self, _: &str) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn live_runs(&self, _: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, run: &str) -> Result<RunStanding, RunHostError> {
        Ok(self
            .standings
            .lock()
            .unwrap()
            .get(run)
            .copied()
            .unwrap_or(RunStanding::Live))
    }
    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

async fn default_host(database: &DatabaseConnection, host: &str) {
    database
        .execute_unprepared(&format!(
            "INSERT INTO app_settings (scope, \"key\", value, updated_at) VALUES \
             ('host', 'instant_launch', '{{\"initial_prompt\":\"\",\"auto_close\":false,\
             \"default_host\":\"{host}\"}}', CURRENT_TIMESTAMP) \
             ON CONFLICT (scope, \"key\") DO UPDATE SET value = excluded.value"
        ))
        .await
        .unwrap();
}

async fn run_host(database: &DatabaseConnection, run: &str) -> String {
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT host FROM agent_runs WHERE id = ?",
            [run.into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "host")
        .unwrap()
}

#[tokio::test]
async fn an_auto_advanced_child_of_a_chat_campaign_launches_on_chat() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    // A chat thread is created on a registered checkout's branch: the
    // serial children share the module checkout, registered here under the
    // root so no child's own placement changes.
    let module_folder = harness.data_directory().join("module-base");
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO worktrees (id,task_id,workspace_slug,project_id,module_id,ticket_seq,\
             repo_root,path,branch,base_branch,base_commit,status,ephemeral,created_at,updated_at) \
             VALUES ('module-checkout',?,NULL,?,?,1,?,?,'main','main','0','active',0,\
             CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
            [
                TASK_ID.into(),
                PROJECT_ID.into(),
                MODULE_ID.into(),
                module_folder.display().to_string().into(),
                module_folder.display().to_string().into(),
            ],
        ))
        .await
        .unwrap();
    default_host(&database, "t3_thread").await;
    let host = Arc::new(TakingHost::default());
    let slot = ChatHostSlot::new();
    slot.install(host.clone());
    let service = service_with_terminal(
        &database,
        launch_service(database.clone(), Arc::new(Runtime::default())).with_chat_host(slot),
    );

    let first = service
        .create_or_press(GraphRunRequest {
            root_id: TASK_ID.to_owned(),
            access: GraphAccess::project(PROJECT_ID),
            mode: Some(ExecutionMode::Serial),
            provider_override: None,
        })
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A]);
    let first_run = first.launched[0].agent_run_id.clone();
    assert_eq!(run_host(&database, &first_run).await, "t3_thread");

    // The campaign keeps the host it resolved: a later change of default
    // does not move its remaining children.
    default_host(&database, "terminal").await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id='{CHILD_A}'; \
             UPDATE agent_runs SET ended_at='2026-12-08 10:00:00', status='failed' \
             WHERE id='{first_run}'"
        ))
        .await
        .unwrap();
    host.standings
        .lock()
        .unwrap()
        .insert(first_run.clone(), RunStanding::Ended);

    let advanced = service.advance(TASK_ID).await.unwrap();
    let launched = advanced
        .launched
        .iter()
        .map(|child| (child.task_id.as_str(), child.agent_run_id.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(launched.len(), 1);
    assert_eq!(launched[0].0, CHILD_B);
    assert_eq!(run_host(&database, launched[0].1).await, "t3_thread");
    assert_eq!(
        *host.started.lock().unwrap(),
        [first_run, launched[0].1.to_owned()]
    );
}

/// A seeded harness with a Chat default and a chat host that takes ticket
/// launches; the root has no worktree row, so its children run in the
/// module checkout (D-33).
async fn chat_press_harness() -> (
    TerminalLifecycleHarness,
    DatabaseConnection,
    Arc<TakingHost>,
    GraphRunService,
) {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    default_host(&database, "t3_thread").await;
    let host = Arc::new(TakingHost::default());
    let slot = ChatHostSlot::new();
    slot.install(host.clone());
    let service = service_with_terminal(
        &database,
        launch_service(database.clone(), Arc::new(Runtime::default())).with_chat_host(slot),
    );
    (harness, database, host, service)
}

fn serial_press() -> GraphRunRequest {
    GraphRunRequest {
        root_id: TASK_ID.to_owned(),
        access: GraphAccess::project(PROJECT_ID),
        mode: Some(ExecutionMode::Serial),
        provider_override: None,
    }
}

#[tokio::test]
async fn a_chat_campaign_runs_in_the_module_checkout_without_a_worktree_row() {
    let (_harness, database, host, service) = chat_press_harness().await;

    let first = service.create_or_press(serial_press()).await.unwrap();

    assert_eq!(task_ids(&first), [CHILD_A]);
    let run = first.launched[0].agent_run_id.clone();
    assert_eq!(run_host(&database, &run).await, "t3_thread");
    assert_eq!(*host.started.lock().unwrap(), [run]);
}

#[tokio::test]
async fn a_chat_campaign_whose_folder_is_not_a_checkout_is_refused_before_any_write() {
    let (harness, database, host, service) = chat_press_harness().await;
    std::fs::remove_dir_all(harness.data_directory().join("module-base/.git")).unwrap();
    let before = row_counts(&database).await;

    let refused = service.create_or_press(serial_press()).await.unwrap_err();

    assert_eq!(refused.code_str(), "chat_folder_not_a_checkout");
    assert_eq!(row_counts(&database).await, before, "nothing written");
    assert!(host.started.lock().unwrap().is_empty());
}

async fn row_counts(database: &DatabaseConnection) -> Vec<(&'static str, i64)> {
    let mut counts = Vec::new();
    for table in ["graph_runs", "agent_runs", "runs_launch_effects"] {
        let count = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                format!("SELECT COUNT(*) AS count FROM {table}"),
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get::<i64>("", "count")
            .unwrap();
        counts.push((table, count));
    }
    counts
}

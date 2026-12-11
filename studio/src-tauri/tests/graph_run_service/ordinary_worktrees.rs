//! Ordinary launch paths retain the nearest shared checkout over real Git.
use super::*;
use ticketry_agent_execution::{RunNowCaller, RunNowRequest, RunNowService};
use ticketry_launch::{LaunchPathsRequest, LaunchPathsService, LaunchScope, TerminalLaunchKind};
use ticketry_work_management::{transition, TransitionOrigin, TransitionWorkItem};
use ticketry_workspace_runtime::{
    RepositoryLocks, WorkspaceOperationJournal, WorktreeCreateService,
};

#[derive(Default)]
struct OrdinaryRuntime {
    inner: Runtime,
    database: Option<DatabaseConnection>,
    directories: Mutex<std::collections::HashMap<String, String>>,
}
#[async_trait]
impl TerminalLaunchRuntime for OrdinaryRuntime {
    async fn observe(&self, run: &str) -> TerminalRuntimeObservation {
        self.inner.observe(run).await
    }
    async fn materialize_and_create(
        &self,
        material: &launch_material::Model,
        checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        let paths = LaunchPathsService::new(self.database.as_ref().unwrap().clone())
            .resolve(LaunchPathsRequest {
                version: 1,
                scope: LaunchScope::Task,
                agent_run_id: material.agent_run_id.clone(),
                project_id: PROJECT_ID.to_owned(),
                module_id: Some(MODULE_ID.to_owned()),
                task_id: Some(material.task_id.clone()),
                document_id: None,
            })
            .await
            .unwrap();
        self.directories
            .lock()
            .unwrap()
            .insert(material.task_id.clone(), paths.working_directory.unwrap());
        self.inner
            .materialize_and_create(material, checkpoint)
            .await
    }
}

#[tokio::test]
async fn ordinary_item_run_now_and_transition_share_the_ancestor_without_run_worktrees() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    let shared = WorktreeCreateService::new(
        database.clone(),
        WorkspaceOperationJournal::new(database.clone()),
        None,
        RepositoryLocks::shared(),
    )
    .create(TASK_ID, &uuid::Uuid::new_v4().to_string())
    .await
    .unwrap()
    .path
    .unwrap();
    let runtime = Arc::new(OrdinaryRuntime {
        database: Some(database.clone()),
        ..Default::default()
    });
    let terminals = launch_service(database.clone(), runtime.clone());
    let mut item = task_shell_request(CHILD_A);
    item.kind = TerminalLaunchKind::Task;
    item.provider = Some("codex".to_owned());
    item.prompt = Some("Run item".to_owned());
    terminals.create(item.clone()).await.unwrap();
    item.client_request_id = "ordinary-module-item".to_owned();
    item.issue_id = EXTERNAL.to_owned();
    item.target_id = EXTERNAL.to_owned();
    item.working_directory_identity = format!("task:{EXTERNAL}");
    terminals.create(item).await.unwrap();
    assert_eq!(
        std::path::Path::new(&runtime.directories.lock().unwrap()[EXTERNAL]),
        harness.data_directory().join("module-base")
    );
    const STORY: &str = "00000000000000000000000000009021";
    const IDEAS: &str = "00000000000000000000000000009022";
    database.execute_unprepared(&format!(r#"
        UPDATE worktracker_state SET name='Implement' WHERE id=(SELECT state_id FROM worktracker_issue WHERE id='{CHILD_A}');
        INSERT INTO worktracker_state(id,project_id,name,"group",color,sort_order,is_protected,created_at,updated_at) VALUES('{IDEAS}','{}','Ideas','backlog','',0,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
        INSERT INTO worktracker_issuetype(id,project_id,name,level,color,sort_order,start_state_id,workflow_revision,is_pathfind,created_at,updated_at) VALUES('{STORY}','{}','Story','task','',10,'{IDEAS}',0,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
        INSERT INTO worktracker_issuetypetransition(issue_type_id,from_state_id,to_state_id,agent_allowed) SELECT '{STORY}','{IDEAS}',state_id,1 FROM worktracker_issue WHERE id='{CHILD_A}';
        UPDATE worktracker_issue SET issue_type_id='{STORY}',state_id='{IDEAS}' WHERE id='{CHILD_B}';
    "#,compact(PROJECT_ID),compact(PROJECT_ID))).await.unwrap();
    let policy = LaunchPolicyResolver::new(database.clone());
    let run_now = RunNowService::new(database.clone(), policy.clone(), terminals.clone(), None);
    run_now
        .execute(RunNowRequest {
            chat_environment_id: None,
            id_or_key: CHILD_B.to_owned(),
            request_identity: "ordinary-run-now".to_owned(),
            caller: RunNowCaller::Human,
            host: None,
        })
        .await
        .unwrap();
    database.execute_unprepared(&format!(r#"
        INSERT INTO worktracker_issuetypetransition(issue_type_id,from_state_id,to_state_id,agent_allowed) SELECT issue_type_id,'{IDEAS}',state_id,1 FROM worktracker_issue WHERE id='{READY}';
        UPDATE worktracker_launchbinding SET auto_start=1;
        UPDATE worktracker_issue SET state_id='{IDEAS}' WHERE id='{READY}';
    "#)).await.unwrap();
    let target = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("SELECT state_id FROM worktracker_issue WHERE id='{CHILD_A}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "state_id")
        .unwrap();
    transition(
        &database,
        TransitionWorkItem {
            id: READY.to_owned(),
            target_state_id: target,
            origin: TransitionOrigin::Human,
        },
        None,
    )
    .await
    .unwrap();
    let report = ExecutionReconciliationService::new(database.clone(), policy, terminals)
        .reconcile_automation(128)
        .await;
    assert!(report.automation_failures.is_empty(), "{report:?}");
    assert_eq!(report.automation_decisions, 1);
    for child in [CHILD_A, CHILD_B, READY] {
        assert_eq!(runtime.directories.lock().unwrap()[child], shared);
    }
    assert_eq!(scalar(&database, "SELECT COUNT(*) FROM worktrees").await, 1);
    assert_eq!(
        scalar(
            &database,
            "SELECT COUNT(*) FROM worktrees WHERE ephemeral=1"
        )
        .await,
        0
    );
    assert_eq!(
        scalar(&database, "SELECT COUNT(*) FROM graph_runs").await,
        0
    );
}

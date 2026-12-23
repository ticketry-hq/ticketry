//! A reconciler can retain a pending decision while MCP delivers that decision.
use async_trait::async_trait;
use sea_orm::ConnectionTrait;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use ticketry_agent_execution::execute_launch_delivery;
use ticketry_launch::TerminalLaunchError;
use ticketry_terminal::{
    CleanupKillResult, CleanupRuntimeObservation, PersistedSessionName, TerminalCleanupRuntime,
    TerminalCleanupService, TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation, VerifiedTerminalRuntime,
};
use ticketry_work_management::{
    create_work_item, open_for_commands, patch_launch_binding, pending, record, CallerScope,
    CreateWorkItem, LaunchPolicyRequest, LaunchPolicyResolver, PatchLaunchBinding, PatchValue,
};

#[path = "../../../../../tests/common/execution_legacy_fixture.rs"]
mod fixture;

#[derive(Default)]
struct Runtime {
    running: AtomicBool,
}

#[async_trait]
impl TerminalLaunchRuntime for Runtime {
    async fn observe(&self, id: &str) -> TerminalRuntimeObservation {
        if self.running.load(Ordering::SeqCst) {
            TerminalRuntimeObservation::Running(VerifiedTerminalRuntime {
                tmux_session_name: PersistedSessionName::for_agent_run(id)
                    .unwrap()
                    .into_string(),
                runtime_namespace: "delivery-replay".to_owned(),
            })
        } else {
            TerminalRuntimeObservation::Missing
        }
    }
    async fn materialize_and_create(
        &self,
        _: &ticketry_entities::launch_material::Model,
        _: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[async_trait]
impl TerminalCleanupRuntime for Runtime {
    async fn inspect(&self, _: &ticketry_entities::session::Model) -> CleanupRuntimeObservation {
        if self.running.load(Ordering::SeqCst) {
            CleanupRuntimeObservation::Running
        } else {
            CleanupRuntimeObservation::Missing
        }
    }
    async fn kill_verified(&self, _: &ticketry_entities::session::Model) -> CleanupKillResult {
        self.running.store(false, Ordering::SeqCst);
        CleanupKillResult::Killed
    }
}

#[tokio::test]
async fn a_reconcilers_stale_decision_does_not_end_a_fresh_storys_acknowledged_launch() {
    let directory = tempfile::tempdir().unwrap();
    fixture::provision_current(directory.path()).await;
    ticketry_runs::adopt(directory.path()).await.unwrap();
    ticketry_terminal::adopt_terminal_persistence(directory.path())
        .await
        .unwrap();
    let database = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    ticketry_work_management::install_workspace_tab_order_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_module_presentation_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_rank_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_project_onboarding_schema(&database)
        .await
        .unwrap();
    ticketry_workspace_runtime::install_pull_request_url_migration(&database)
        .await
        .unwrap();
    ticketry_work_management::install_module_links_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(fixture::MODULE, directory.path().to_str().unwrap())
        .await
        .unwrap();
    // The adoption fixture calls its task type Implementation; this scenario is a Story.
    database.execute_unprepared("UPDATE worktracker_issuetype SET name = 'Story' WHERE id = '00000000000000000000000000089304'").await.unwrap();
    ticketry_work_management::install_launch_binding_profile_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_stage_skills_schema(&database)
        .await
        .unwrap();
    patch_launch_binding(
        &database,
        PatchLaunchBinding {
            pipeline: ticketry_work_management::PatchValue::Unset,
            issue_type_id: "00000000000000000000000000089304".to_owned(),
            state_id: "00000000000000000000000000089302".to_owned(),
            workflow_revision: 0,
            prompt: PatchValue::Value("Implement this Story.".to_owned()),
            model_id: PatchValue::Value("00000000000000000000000000089371".to_owned()),
            required_skills: PatchValue::Value(vec![]),
            stage_skills: PatchValue::Value(vec![]),
            profile: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Value(false),
            subtree_run_enabled: PatchValue::Value(false),
        },
    )
    .await
    .unwrap();
    let story = create_work_item(
        &database,
        CreateWorkItem {
            sprint_id: None,
            project_id: fixture::PROJECT.to_owned(),
            name: "Fresh Story".to_owned(),
            issue_type_id: "00000000000000000000000000089304".to_owned(),
            description: None,
            state_id: None,
            parent_id: Some(fixture::MODULE.to_owned()),
        },
        None,
    )
    .await
    .unwrap();
    let decision = LaunchPolicyResolver::new(database.clone())
        .resolve(LaunchPolicyRequest {
            chat_environment_id: None,
            task_id: story,
            destination_state_id: None,
            provider_override: None,
            caller_scope: CallerScope::Interactive,
            idempotency_key: uuid::Uuid::new_v4().simple().to_string(),
            handoff: false,
            host: None,
            pick: Default::default(),
        })
        .await
        .unwrap();
    record(&database, &decision).await.unwrap();
    // The reconciler has already read this pending decision when MCP delivers it.
    let stale = pending(&database, 25)
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.decision_id == decision.decision_id)
        .unwrap();
    let runtime = Arc::new(Runtime::default());
    let mcp = TerminalLaunchService::new(database.clone(), runtime.clone());
    let reconciler = TerminalLaunchService::new(database.clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(database.clone(), runtime.clone());
    let first = execute_launch_delivery(&database, &mcp, &cleanup, &decision)
        .await
        .unwrap();
    let replay = execute_launch_delivery(&database, &reconciler, &cleanup, &stale)
        .await
        .unwrap();
    assert_eq!(replay.agent_run_id, first.agent_run_id);
    let replayed = {
        use sea_orm::EntityTrait as _;
        ticketry_entities::session::Entity::find_by_id(&replay.agent_run_id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
    };
    assert!(
        replayed.terminated_at.is_none(),
        "replay must acknowledge the live session"
    );
    assert!(
        runtime.running.load(Ordering::SeqCst),
        "replay must preserve the launched runtime"
    );
}

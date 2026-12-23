//! Real pipeline/Git integration followed by production Review delivery.
use super::stage_pipeline_fixture::{git, Agent};
use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, EntityTrait, Set};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use ticketry_agent_execution::{
    execute_launch_delivery, install_stage_pipeline_schema, StagePipelineService,
};
use ticketry_entities::{agent_run, session, worktree};
use ticketry_launch::{CreateTerminalSession, TerminalLaunchError};
use ticketry_terminal::{
    CleanupKillResult, CleanupRuntimeObservation, TerminalCleanupRuntime, TerminalCleanupService,
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation, VerifiedTerminalRuntime,
};
use ticketry_work_management::{
    CallerScope, LaunchPolicyDecision, ModuleLinkInput, StagePipelineDefinition, StagePipelineStep,
    StagePipelineStepKind,
};

#[path = "../../../../../tests/common/execution_legacy_fixture.rs"]
mod legacy;
use legacy::{CLAIMED_CHILD, MODULE, PARALLEL_ROOT, PROJECT};

#[derive(Default)]
pub(super) struct ProviderBoundary(pub(super) Mutex<Vec<String>>);
#[async_trait]
impl TerminalLaunchRuntime for ProviderBoundary {
    async fn preflight(&self, _: &CreateTerminalSession) -> Result<(), TerminalLaunchError> {
        Ok(())
    }
    async fn observe(&self, id: &str) -> TerminalRuntimeObservation {
        if !self.0.lock().unwrap().iter().any(|created| created == id) {
            return TerminalRuntimeObservation::Missing;
        }
        TerminalRuntimeObservation::Running(VerifiedTerminalRuntime {
            tmux_session_name: ticketry_terminal::PersistedSessionName::for_agent_run(id)
                .unwrap()
                .into_string(),
            runtime_namespace: "disposable-review-provider".into(),
        })
    }
    async fn materialize_and_create(
        &self,
        material: &ticketry_entities::launch_material::Model,
        _: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        self.0.lock().unwrap().push(material.agent_run_id.clone());
        Ok(())
    }
}
#[async_trait]
impl TerminalCleanupRuntime for ProviderBoundary {
    async fn inspect(&self, _: &session::Model) -> CleanupRuntimeObservation {
        CleanupRuntimeObservation::Missing
    }
    async fn kill_verified(&self, _: &session::Model) -> CleanupKillResult {
        CleanupKillResult::Killed
    }
}

fn step(id: &str, kind: StagePipelineStepKind) -> StagePipelineStep {
    StagePipelineStep {
        id: id.into(),
        name: id.into(),
        kind,
        prompt: Some(id.into()),
        skills: vec![],
        command: None,
        timeout_seconds: None,
    }
}
pub(super) fn decision(id: &str, repo: &Path) -> LaunchPolicyDecision {
    LaunchPolicyDecision {
        chat_environment_id: None,
        version: 3,
        decision_id: format!("decision-{id}"),
        policy_identity: "binding:1".into(),
        policy_version: 1,
        caller_scope: CallerScope::RunNow,
        idempotency_key: format!("request-{id}"),
        handoff: false,
        host: None,
        task_id: id.into(),
        project_id: PROJECT.into(),
        issue_type_id: "00000000000000000000000000089304".into(),
        state_id: "00000000000000000000000000089302".into(),
        state_name: Some("Implement".into()),
        prompt: "Implement".into(),
        required_skills: vec![],
        stage_skills: vec![],
        provider: "codex".into(),
        profile: None,
        model: Some("slice6-model".into()),
        reasoning: None,
        module_link: ModuleLinkInput {
            module_id: MODULE.into(),
            path: Some(repo.display().to_string()),
        },
        pipeline: Some(StagePipelineDefinition {
            version: 1,
            success_state_id: "review".into(),
            steps: vec![
                step("build", StagePipelineStepKind::Agent),
                step("merge", StagePipelineStepKind::Merge),
            ],
        }),
        picked: false,
        account: None,
        note: None,
        run_on_mac: None,
    }
}
pub(super) async fn database(root: &Path, repo: &Path) -> DatabaseConnection {
    legacy::provision_current(root).await;
    ticketry_runs::adopt(root).await.unwrap();
    ticketry_terminal::adopt_terminal_persistence(root)
        .await
        .unwrap();
    let db = ticketry_work_management::open_for_commands(&root.join("state.db"))
        .await
        .unwrap();
    ticketry_work_management::install_project_onboarding_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_workspace_tab_order_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_module_presentation_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_rank_schema(&db)
        .await
        .unwrap();
    ticketry_workspace_runtime::install_pull_request_url_migration(&db)
        .await
        .unwrap();
    ticketry_workspace_runtime::install_workspace_operations(&db)
        .await
        .unwrap();
    install_stage_pipeline_schema(&db).await.unwrap();
    ticketry_work_management::install_workflow_handoff_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_profile_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_stage_skills_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_pipeline_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::install_module_links_schema(&db)
        .await
        .unwrap();
    ticketry_work_management::ModuleLinkStore::new(db.clone())
        .set(MODULE, repo.to_str().unwrap())
        .await
        .unwrap();
    db.execute_unprepared("DELETE FROM worktrees")
        .await
        .unwrap();
    db
}
pub(super) async fn child(db: &DatabaseConnection, repo: &Path, root: &Path, id: &str) -> PathBuf {
    let path = root.join(id);
    git(repo, &["worktree", "add", "-b", id, path.to_str().unwrap()]);
    worktree::Entity::insert(worktree::ActiveModel {
        id: Set(format!("tree-{id}")),
        task_id: Set(id.into()),
        module_id: Set(Some(MODULE.into())),
        project_id: Set(Some(PROJECT.into())),
        repo_root: Set(repo.display().to_string()),
        path: Set(path.display().to_string()),
        branch: Set(id.into()),
        base_branch: Set("main".into()),
        base_commit: Set(git(repo, &["rev-parse", "main"])),
        status: Set("active".into()),
        ephemeral: Set(true),
        created_at: Set("2026-10-14T00:00:00Z".into()),
        updated_at: Set("2026-10-14T00:00:00Z".into()),
        ..Default::default()
    })
    .exec(db)
    .await
    .unwrap();
    path
}
async fn review_handoff(pipeline: bool, existing: bool) {
    let root = tempfile::tempdir().unwrap();
    let repo = root.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.email", "fixture@example.test"]);
    git(&repo, &["config", "user.name", "Fixture"]);
    std::fs::write(repo.join("base"), "base").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "base"]);
    let db = database(root.path(), &repo).await;
    let a = child(&db, &repo, root.path(), CLAIMED_CHILD).await;
    let b = child(&db, &repo, root.path(), PARALLEL_ROOT).await;
    let service = StagePipelineService::with_agent(db.clone(), Arc::new(Agent::default()));
    for (id, path, file) in [(CLAIMED_CHILD, &a, "a.txt"), (PARALLEL_ROOT, &b, "b.txt")] {
        service
            .start(&decision(id, &repo), path.display().to_string(), None)
            .await
            .unwrap();
        std::fs::write(path.join(file), file).unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "-m", file]);
        let run = format!("agent-{id}");
        service.complete(&run, true, None).await.unwrap();
        if id == PARALLEL_ROOT {
            git(path, &["rebase", "main"]);
        }
        assert_eq!(
            service.complete(&run, true, None).await.unwrap().status,
            "succeeded"
        );
    }
    assert!(repo.join("a.txt").exists() && repo.join("b.txt").exists());
    assert!(!a.join("b.txt").exists(), "old child is demonstrably stale");
    let old = uuid::Uuid::new_v4().to_string();
    agent_run::Entity::insert(agent_run::ActiveModel {
        id: Set(old.clone()),
        issue_id: Set(CLAIMED_CHILD.into()),
        agent: Set(Some("codex".into())),
        status: Set("running".into()),
        started_at: Set("2026-10-14T00:00:00Z".into()),
        cwd: Set(Some(a.display().to_string())),
        scope: Set("task".into()),
        workflow_chat: Set(true),
        launch_unattended: Set(false),
        ..Default::default()
    })
    .exec(&db)
    .await
    .unwrap();
    session::Entity::insert(session::ActiveModel {
        agent_run_id: Set(old.clone()),
        tmux_session_name: Set(ticketry_terminal::PersistedSessionName::for_agent_run(&old)
            .unwrap()
            .into_string()),
        task_id: Set(CLAIMED_CHILD.into()),
        module_id: Set(MODULE.into()),
        project_id: Set(PROJECT.into()),
        created_at: Set("2026-10-14T00:00:00Z".into()),
        scope: Set("task".into()),
        runtime_cleanup_pending: Set(false),
        output_sequence: Set(0),
        agent: Set(Some("codex".into())),
        ..Default::default()
    })
    .exec(&db)
    .await
    .unwrap();
    let review =
        super::post_integration_workflow::review_decision(&db, CLAIMED_CHILD, PROJECT, pipeline)
            .await;
    let runtime = Arc::new(ProviderBoundary::default());
    let launch = TerminalLaunchService::new(db.clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(db.clone(), runtime.clone());
    let delivered = if existing {
        let run = StagePipelineService::production(db.clone(), launch, cleanup)
            .start(&review, repo.display().to_string(), Some(old.clone()))
            .await
            .unwrap();
        assert_eq!(
            run.status, "running",
            "Review must replace the stale pipeline session: {:?}",
            run.held_reason
        );
        ticketry_agent_execution::LaunchedRun::from_session(
            &session::Entity::find_by_id(run.agent_run_id.unwrap())
                .one(&db)
                .await
                .unwrap()
                .unwrap(),
        )
    } else {
        execute_launch_delivery(&db, &launch, &cleanup, &review)
            .await
            .expect("Review must launch fresh rather than type into the stale child")
    };
    assert_ne!(delivered.agent_run_id, old);
    assert_eq!(
        runtime.0.lock().unwrap().as_slice(),
        &[delivered.agent_run_id.clone()]
    );
    let runs = ticketry_runs::RunsServices::new(db.clone());
    let authoritative = runs
        .queries()
        .runs()
        .find(&delivered.agent_run_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        Path::new(authoritative.cwd.as_deref().unwrap())
            .canonicalize()
            .unwrap(),
        repo.canonicalize().unwrap()
    );
    assert_eq!(authoritative.launch_state.as_deref(), Some("Review"));
    assert!(runs
        .queries()
        .runs()
        .find(&old)
        .await
        .unwrap()
        .unwrap()
        .ended_at
        .is_some());
    if !existing {
        let attempts = runs
            .attempts()
            .latest(PROJECT, Some(CLAIMED_CHILD))
            .await
            .unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].delivery_mode.as_deref(), Some("started_fresh"));
        assert_eq!(
            attempts[0].agent_run_id.as_deref(),
            Some(delivered.agent_run_id.as_str())
        );
    }
}

#[tokio::test]
async fn integrated_child_review_handoff_starts_in_shared_checkout_with_sibling_work() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    review_handoff(false, false).await;
}
#[tokio::test]
async fn review_pipeline_replaces_a_live_agent_in_an_integrated_checkout() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    review_handoff(true, false).await;
}

#[tokio::test]
async fn review_pipeline_replaces_its_existing_agent_after_checkout_integration() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    review_handoff(true, true).await;
}

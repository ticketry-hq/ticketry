//! Parallel campaign acceptance at the graph service and pipeline agent seams.
use super::*;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use std::path::{Path, PathBuf};
use ticketry_agent_execution::{StagePipelineAgent, StagePipelineService};
use ticketry_entities::{stage_pipeline_run, stage_pipeline_step_attempt, worktree};
use ticketry_launch::{LaunchPathsRequest, LaunchPathsService, LaunchScope};
use ticketry_work_management::{LaunchPolicyDecision, TransitionOrigin, TransitionWorkItem};

#[derive(Default)]
struct ScriptedLaunch {
    inner: Runtime,
    database: Option<DatabaseConnection>,
    directories: Mutex<std::collections::HashMap<String, String>>,
}
#[async_trait]
impl TerminalLaunchRuntime for ScriptedLaunch {
    async fn observe(&self, run: &str) -> TerminalRuntimeObservation {
        self.inner.observe(run).await
    }
    async fn materialize_and_create(
        &self,
        material: &launch_material::Model,
        checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        let path = LaunchPathsService::new(self.database.as_ref().unwrap().clone())
            .resolve(LaunchPathsRequest {
                version: 1,
                scope: LaunchScope::Task,
                agent_run_id: material.agent_run_id.clone(),
                project_id: PROJECT_ID.into(),
                module_id: Some(MODULE_ID.into()),
                task_id: Some(material.task_id.clone()),
                document_id: None,
            })
            .await
            .unwrap()
            .working_directory
            .unwrap();
        self.directories
            .lock()
            .unwrap()
            .insert(material.task_id.clone(), path);
        self.inner
            .materialize_and_create(material, checkpoint)
            .await
    }
}
struct ScriptedAgent {
    database: DatabaseConnection,
    prompts: Mutex<Vec<(String, String)>>,
}
#[async_trait]
impl StagePipelineAgent for ScriptedAgent {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        existing: Option<&str>,
        prompt: String,
        _: &str,
    ) -> Result<String, String> {
        let task = compact(&decision.task_id);
        self.prompts
            .lock()
            .unwrap()
            .push((task.clone(), prompt.clone()));
        assert!(
            prompt.contains("Merge step"),
            "initial stage was already delivered by campaign launch: {prompt}"
        );
        let row = worktree::Entity::find()
            .filter(worktree::Column::TaskId.eq(task))
            .one(&self.database)
            .await
            .unwrap()
            .unwrap();
        run_worktrees::git(Path::new(&row.path), &["rebase", &row.base_branch]);
        Ok(existing
            .expect("pipeline must preserve its live agent run")
            .into())
    }
    async fn success(&self, decision: &LaunchPolicyDecision, state: &str) -> Result<(), String> {
        ticketry_work_management::transition(
            &self.database,
            TransitionWorkItem {
                id: decision.task_id.clone(),
                target_state_id: state.into(),
                origin: TransitionOrigin::Pipeline,
            },
            None,
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
}
async fn pipeline(database: &DatabaseConnection, child: &str) -> stage_pipeline_run::Model {
    stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::IssueId.eq(child))
        .one(database)
        .await
        .unwrap()
        .expect("graph launch adopts immutable pipeline")
}
async fn merge_attempt(
    database: &DatabaseConnection,
    run: &stage_pipeline_run::Model,
) -> stage_pipeline_step_attempt::Model {
    stage_pipeline_step_attempt::Entity::find()
        .filter(stage_pipeline_step_attempt::Column::PipelineRunId.eq(&run.id))
        .filter(stage_pipeline_step_attempt::Column::StepKind.eq("merge"))
        .one(database)
        .await
        .unwrap()
        .unwrap()
}
fn stage_commit(path: &Path, name: &str) {
    std::fs::write(path.join(name), format!("{name}\n")).unwrap();
    run_worktrees::git(path, &["add", "."]);
    run_worktrees::git(path, &["commit", "-m", name]);
}

#[tokio::test]
async fn one_parallel_press_integrates_fifo_and_launches_blocked_child_from_postmerge_base() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    let repository = harness.data_directory().join("module-base");
    let original_tip = run_worktrees::git(&repository, &["rev-parse", "main"]);
    database.execute_unprepared(&format!(
        "UPDATE worktracker_issue SET is_archived=1 WHERE id='{READY}'; \
         INSERT INTO worktracker_issue_blocked_by(from_issue_id,to_issue_id) VALUES ('{BLOCKED}','{CHILD_A}'); \
         DELETE FROM worktracker_issuetypetransition WHERE issue_type_id=(SELECT issue_type_id FROM worktracker_issue WHERE id='{CHILD_A}'); \
         INSERT INTO worktracker_issuetypetransition(issue_type_id,from_state_id,to_state_id,agent_allowed,handoff) \
         SELECT issue_type_id,state_id,'{REVIEW}',1,0 FROM worktracker_issue WHERE id='{CHILD_A}'"
    )).await.unwrap();
    let terminal_runtime = Arc::new(ScriptedLaunch {
        database: Some(database.clone()),
        ..Default::default()
    });
    let graph = service_with_terminal(
        &database,
        launch_service(database.clone(), terminal_runtime.clone()),
    );
    let pressed = graph
        .create_or_press(GraphRunRequest {
            root_id: TASK_ID.into(),
            access: GraphAccess::caller_roots(PROJECT_ID, [TASK_ID]),
            mode: Some(ExecutionMode::Parallel),
            provider_override: None,
        })
        .await
        .unwrap();
    assert_eq!(task_ids(&pressed), [CHILD_A, CHILD_B]);
    assert!(!terminal_runtime
        .directories
        .lock()
        .unwrap()
        .contains_key(BLOCKED));
    let a = pipeline(&database, CHILD_A).await;
    let b = pipeline(&database, CHILD_B).await;
    let agent = Arc::new(ScriptedAgent {
        database: database.clone(),
        prompts: Mutex::default(),
    });
    let pipelines = StagePipelineService::with_agent(database.clone(), agent.clone());
    stage_commit(Path::new(&a.checkout_path), "child-a.txt");
    stage_commit(Path::new(&b.checkout_path), "child-b.txt");
    pipelines
        .complete(
            a.agent_run_id.as_deref().unwrap(),
            true,
            Some("stage A committed".into()),
        )
        .await
        .unwrap();
    pipelines
        .complete(
            b.agent_run_id.as_deref().unwrap(),
            true,
            Some("stage B committed".into()),
        )
        .await
        .unwrap();
    let a_merge = merge_attempt(&database, &a).await;
    let b_merge = merge_attempt(&database, &b).await;
    assert_eq!(a_merge.merge_phase.as_deref(), Some("rebasing"));
    assert_eq!(b_merge.merge_phase.as_deref(), Some("waiting_for_turn"));
    assert!(a_merge.requested_at <= b_merge.requested_at);
    {
        let prompts = agent.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 1, "nothing is typed for waiting B");
        assert_eq!(prompts[0].0, CHILD_A);
        for required in [
            a.checkout_path.as_str(),
            "Branch: wt/CODIN-9001-child-a",
            "Base branch: main",
            original_tip.as_str(),
            "Re-run checks:",
            "3 attempts remaining",
        ] {
            assert!(
                prompts[0].1.contains(required),
                "missing {required}: {}",
                prompts[0].1
            );
        }
    }
    // An agent cannot release its dependent by bypassing the Merge step.
    let premature = ticketry_work_management::transition(
        &database,
        TransitionWorkItem {
            id: CHILD_A.into(),
            target_state_id: REVIEW.into(),
            origin: TransitionOrigin::Agent,
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(premature.code(), "pipeline_in_progress");
    assert!(graph.advance(TASK_ID).await.unwrap().launched.is_empty());
    pipelines
        .complete(
            a.agent_run_id.as_deref().unwrap(),
            true,
            Some("A rebased".into()),
        )
        .await
        .unwrap();
    assert_eq!(pipelines.get(&a.id).await.unwrap().status, "succeeded");
    let landed_a = merge_attempt(&database, &a).await;
    assert_eq!(landed_a.merge_phase.as_deref(), Some("integrated"));
    assert!(landed_a
        .integrated_range
        .as_deref()
        .unwrap()
        .starts_with(&format!("{original_tip}..")));
    let a_tip = run_worktrees::git(&repository, &["rev-parse", "main"]);
    let continued = graph.advance(TASK_ID).await.unwrap();
    assert_eq!(
        continued
            .launched
            .iter()
            .map(|child| child.task_id.as_str())
            .collect::<Vec<_>>(),
        [BLOCKED]
    );
    let c = worktree::Entity::find()
        .filter(worktree::Column::TaskId.eq(BLOCKED))
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.base_commit, a_tip);
    assert_eq!(
        run_worktrees::git(Path::new(&c.path), &["rev-parse", "HEAD"]),
        a_tip
    );
    assert!(PathBuf::from(&c.path).join("child-a.txt").exists());
    pipelines.advance(&b.id).await.unwrap();
    assert_eq!(agent.prompts.lock().unwrap().len(), 2);
    pipelines
        .complete(
            b.agent_run_id.as_deref().unwrap(),
            true,
            Some("B rebased".into()),
        )
        .await
        .unwrap();
    assert_eq!(pipelines.get(&b.id).await.unwrap().status, "succeeded");
    assert_eq!(
        merge_attempt(&database, &b).await.merge_phase.as_deref(),
        Some("integrated")
    );
    assert_eq!(
        run_worktrees::git(&repository, &["rev-list", "--count", "main"]),
        "3"
    );
    assert_eq!(
        run_worktrees::git(&repository, &["rev-list", "--merges", "main"]),
        ""
    );
    assert!(repository.join("child-a.txt").exists());
    assert!(repository.join("child-b.txt").exists());
}

//! Recover the state move through the public service after real Git integration.
use super::super::{
    post_integration_handoff as fixture,
    stage_pipeline_fixture::{git, Agent},
};
use async_trait::async_trait;
use sea_orm::{DatabaseConnection, EntityTrait, Set};
use seaography::{Builder, BuilderContext};
use std::{path::PathBuf, sync::Arc};
use ticketry_agent_execution::{StagePipelineAgent, StagePipelineService};
use ticketry_entities::{issue_type, stage_pipeline_step_attempt, state};
use ticketry_work_management::{
    create_transition, transition, LaunchPolicyDecision, NewTransition, TransitionOrigin,
    TransitionWorkItem,
};
use ticketry_workspace_runtime::{
    RepositoryLocks, WorkspaceOperationJournal, WorktreeDiscardService,
};

pub(super) const TASK: &str = "00000000000000000000000000089307";
pub(super) const TYPE: &str = "00000000000000000000000000089304";
pub(super) const IMPLEMENT: &str = "00000000000000000000000000089302";
pub(super) const REVIEW: &str = "00000000000000000000000000002971";

pub(super) struct WorkflowAgent {
    pub(super) db: DatabaseConnection,
    pub(super) provider: Arc<Agent>,
}
#[async_trait]
impl StagePipelineAgent for WorkflowAgent {
    async fn deliver(
        &self,
        d: &LaunchPolicyDecision,
        run: Option<&str>,
        prompt: String,
        attempt: &str,
    ) -> Result<String, String> {
        self.provider.deliver(d, run, prompt, attempt).await
    }
    async fn success(&self, d: &LaunchPolicyDecision, target: &str) -> Result<(), String> {
        // Only provider delivery is substituted. Workflow refusals and repair use
        // the production restricted transition seam, never fabricated success.
        transition(
            &self.db,
            TransitionWorkItem {
                id: d.task_id.clone(),
                target_state_id: target.into(),
                origin: TransitionOrigin::Pipeline,
            },
            None,
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
}

pub(super) struct RecoveryFixture {
    _root: tempfile::TempDir,
    pub(super) repo: PathBuf,
    pub(super) checkout: PathBuf,
    pub(super) db: DatabaseConnection,
    pub(super) provider: Arc<Agent>,
    pub(super) service: StagePipelineService,
}
impl RecoveryFixture {
    pub(super) async fn new(target: &str) -> (Self, String) {
        Self::with_merge_retry(target, false).await
    }
    pub(super) async fn after_merge_retry(target: &str) -> (Self, String) {
        Self::with_merge_retry(target, true).await
    }
    async fn with_merge_retry(target: &str, retry_merge: bool) -> (Self, String) {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.email", "fixture@example.test"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        std::fs::write(repo.join("base"), "base\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-m", "base"]);
        let db = fixture::database(root.path(), &repo).await;
        let checkout = fixture::child(&db, &repo, root.path(), TASK).await;
        let provider = Arc::new(Agent::default());
        let service = StagePipelineService::with_agent(
            db.clone(),
            Arc::new(WorkflowAgent {
                db: db.clone(),
                provider: provider.clone(),
            }),
        );
        let mut decision = fixture::decision(TASK, &repo);
        decision.pipeline.as_mut().unwrap().success_state_id = target.into();
        let started = service
            .start(&decision, checkout.display().to_string(), None)
            .await
            .unwrap();
        std::fs::write(checkout.join("integrated.txt"), "finished work\n").unwrap();
        git(&checkout, &["add", "."]);
        git(&checkout, &["commit", "-m", "finished work"]);
        service
            .complete(&format!("agent-{TASK}"), true, None)
            .await
            .unwrap();
        let mut run_id = started.id.clone();
        if retry_merge {
            for number in 1..=3 {
                let failed = service
                    .complete(
                        &format!("agent-{TASK}"),
                        false,
                        Some(format!("Merge failure {number}")),
                    )
                    .await
                    .unwrap();
                assert_eq!(failed.status, if number == 3 { "held" } else { "running" });
            }
            let resumed = service.retry(&run_id).await.unwrap();
            assert_ne!(resumed.id, run_id);
            run_id = resumed.id;
        }
        let held = service
            .complete(
                &format!("agent-{TASK}"),
                true,
                Some("rebased and verified".into()),
            )
            .await
            .unwrap();
        assert_eq!(held.status, "held");
        assert!(held
            .held_reason
            .as_deref()
            .unwrap()
            .starts_with("success_transition_refused:"));
        assert_eq!(
            std::fs::read_to_string(repo.join("integrated.txt")).unwrap(),
            "finished work\n"
        );
        (
            Self {
                _root: root,
                repo,
                checkout,
                db,
                provider,
                service,
            },
            run_id,
        )
    }
    pub(super) async fn repair_edge(&self, allowed: bool) {
        self.repair_edge_with(allowed, false).await;
    }
    pub(super) async fn repair_edge_with(&self, allowed: bool, handoff: bool) {
        let now = chrono::Utc::now().naive_utc();
        state::Entity::insert(state::ActiveModel {
            id: Set(REVIEW.into()),
            project_id: Set("00000000000000000000000000089301".into()),
            name: Set("Review".into()),
            group: Set("started".into()),
            color: Set(String::new()),
            sort_order: Set(10),
            is_protected: Set(false),
            created_at: Set(now),
            updated_at: Set(now),
        })
        .exec(&self.db)
        .await
        .unwrap();
        let revision = issue_type::Entity::find_by_id(TYPE)
            .one(&self.db)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision;
        create_transition(
            &self.db,
            NewTransition {
                issue_type_id: TYPE.into(),
                from_state_id: IMPLEMENT.into(),
                to_state_id: REVIEW.into(),
                agent_allowed: allowed,
                handoff,
                workflow_revision: revision,
            },
        )
        .await
        .unwrap();
    }
    pub(super) async fn evidence(&self) -> serde_json::Value {
        let context = Box::leak(Box::new(BuilderContext::default()));
        let mut builder = Builder::new(context, self.db.clone());
        seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
        let schema = builder
            .schema_builder()
            .data(self.db.clone())
            .finish()
            .unwrap();
        let result = schema.execute("{ stagePipelineStepAttempts { nodes { id pipelineRunId stepKind status attemptNumber mergePhase integratedRange agentSummary } } }").await;
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        serde_json::to_value(result.data).unwrap()
    }
    pub(super) async fn alternate_edge(&self) -> &'static str {
        let other = "00000000000000000000000000002972";
        let now = chrono::Utc::now().naive_utc();
        state::Entity::insert(state::ActiveModel {
            id: Set(other.into()),
            project_id: Set("00000000000000000000000000089301".into()),
            name: Set("Alternate".into()),
            group: Set("started".into()),
            color: Set(String::new()),
            sort_order: Set(11),
            is_protected: Set(false),
            created_at: Set(now),
            updated_at: Set(now),
        })
        .exec(&self.db)
        .await
        .unwrap();
        let revision = issue_type::Entity::find_by_id(TYPE)
            .one(&self.db)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision;
        create_transition(
            &self.db,
            NewTransition {
                issue_type_id: TYPE.into(),
                from_state_id: IMPLEMENT.into(),
                to_state_id: other.into(),
                agent_allowed: true,
                handoff: false,
                workflow_revision: revision,
            },
        )
        .await
        .unwrap();
        other
    }
    pub(super) async fn cleanup(&self) {
        let cleanup = WorktreeDiscardService::new(
            self.db.clone(),
            WorkspaceOperationJournal::new(self.db.clone()),
            None,
            RepositoryLocks::shared(),
        );
        assert_eq!(cleanup.sweep_integrated().await.unwrap(), 1);
        assert!(!self.checkout.exists());
    }
}

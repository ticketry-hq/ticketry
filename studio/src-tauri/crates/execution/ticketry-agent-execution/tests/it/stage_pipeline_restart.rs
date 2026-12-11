//! Direct pipeline creation cannot supersede a completed pipeline's final-move hold.
use super::stage_pipeline_fixture::{git, Agent, Fixture};
use async_trait::async_trait;
use std::sync::Arc;
use ticketry_agent_execution::{StagePipelineAgent, StagePipelineService};
use ticketry_work_management::LaunchPolicyDecision;

#[derive(Default)]
struct RefusedSuccess(Agent);
#[async_trait]
impl StagePipelineAgent for RefusedSuccess {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        existing: Option<&str>,
        prompt: String,
        attempt: &str,
    ) -> Result<String, String> {
        self.0.deliver(decision, existing, prompt, attempt).await
    }
    async fn success(&self, _: &LaunchPolicyDecision, _: &str) -> Result<(), String> {
        Err("workflow transition refused".into())
    }
}

#[tokio::test]
async fn direct_start_preserves_success_hold_and_integrated_evidence() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    for cleanup in [false, true] {
        preserve_hold_in_shared_checkout(cleanup).await;
    }
}

async fn preserve_hold_in_shared_checkout(cleanup: bool) {
    let f = Fixture::new().await;
    let child = f.child("restartsuccess", "module").await;
    let boundary = Arc::new(RefusedSuccess::default());
    let service = StagePipelineService::with_agent(f.db.clone(), boundary.clone());
    let initial = service
        .start(
            &f.decision("restartsuccess", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(child.join("integrated.txt"), "integrated work\n").unwrap();
    git(&child, &["add", "."]);
    git(&child, &["commit", "-m", "integrated work"]);
    let tip = git(&child, &["rev-parse", "HEAD"]);
    service
        .complete("agent-restartsuccess", true, None)
        .await
        .unwrap();
    let held = service
        .complete("agent-restartsuccess", true, None)
        .await
        .unwrap();
    assert_eq!(held.status, "held");
    assert!(held
        .held_reason
        .as_deref()
        .unwrap()
        .starts_with("success_transition_refused:"));
    assert_eq!(git(&f.repo, &["rev-parse", "HEAD"]), tip);

    let before = attempts(&f).await;
    if cleanup {
        use sea_orm::{ConnectionTrait, Schema};
        use ticketry_entities::{agent_run, session};
        use ticketry_workspace_runtime::{
            RepositoryLocks, WorkspaceOperationJournal, WorktreeDiscardService,
        };
        let backend = f.db.get_database_backend();
        let schema = Schema::new(backend);
        for table in [
            schema.create_table_from_entity(agent_run::Entity),
            schema.create_table_from_entity(session::Entity),
        ] {
            f.db.execute_raw(backend.build(&table)).await.unwrap();
        }
        let discard = WorktreeDiscardService::new(
            f.db.clone(),
            WorkspaceOperationJournal::new(f.db.clone()),
            None,
            RepositoryLocks::shared(),
        );
        assert_eq!(discard.sweep_integrated().await.unwrap(), 1);
        assert!(!child.exists());
        assert_eq!(service.get(&initial.id).await.unwrap().status, "held");
    }
    let mut decision = f.decision("restartsuccess", "module");
    decision.decision_id = "fresh-authored-pipeline".into();
    decision.pipeline.as_mut().unwrap().steps.truncate(1);
    let refused = service
        .start(&decision, f.repo.to_str().unwrap().into(), None)
        .await
        .unwrap_err();
    assert_eq!(refused, "pipeline_already_active");
    assert_eq!(service.get(&initial.id).await.unwrap(), held);
    assert_eq!(attempts(&f).await, before);
    let before = before.as_array().unwrap();
    assert!(before
        .iter()
        .any(|row| row["mergePhase"] == "integrated" && row["status"] == "passed"));
    assert_eq!(
        boundary.0.deliveries.lock().unwrap().len(),
        2,
        "the existing pipeline delivered only its Agent and Merge steps"
    );
}

async fn attempts(f: &Fixture) -> serde_json::Value {
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::stage_pipeline_step_attempt;
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema.execute("{ stagePipelineStepAttempts { nodes { id pipelineRunId stepKind status mergePhase integratedRange } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    serde_json::to_value(response.data).unwrap()["stagePipelineStepAttempts"]["nodes"].clone()
}

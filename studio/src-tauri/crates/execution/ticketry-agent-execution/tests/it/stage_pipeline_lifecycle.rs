//! Lifecycle delivery races are observable through the next child's public Merge admission.
use super::stage_pipeline_fixture::{Agent, Fixture};
use async_trait::async_trait;
use sea_orm::{EntityTrait, Set};
use std::sync::Arc;
use ticketry_agent_execution::{StagePipelineAgent, StagePipelineService};
use ticketry_work_management::LaunchPolicyDecision;

struct ExitsDuringMergeDelivery {
    database: sea_orm::DatabaseConnection,
    recorder: Arc<Agent>,
}
#[async_trait]
impl StagePipelineAgent for ExitsDuringMergeDelivery {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        existing: Option<&str>,
        prompt: String,
        attempt: &str,
    ) -> Result<String, String> {
        let exiting = decision.task_id == "exiting" && prompt.contains("Merge step");
        let delivered = self
            .recorder
            .deliver(decision, existing, prompt, attempt)
            .await?;
        if !exiting {
            return Ok(delivered);
        }
        let id = "new-merge-agent";
        ticketry_entities::agent_run::Entity::insert(ticketry_entities::agent_run::ActiveModel {
            id: Set(id.into()),
            issue_id: Set(decision.task_id.clone()),
            status: Set("running".into()),
            started_at: Set("2026-10-13T00:00:00Z".into()),
            scope: Set("task".into()),
            launch_unattended: Set(false),
            ..Default::default()
        })
        .exec(&self.database)
        .await
        .map_err(|e| e.to_string())?;
        ticketry_runs::RunsServices::new(self.database.clone())
            .lifecycle()
            .apply_terminal_fact(ticketry_runs::TerminalFact {
                agent_run_id: id.into(),
                outcome: ticketry_runs::TerminalOutcome::Exited,
                occurred_at: "2026-10-13T00:00:01Z".into(),
                exit_code: Some(0),
            })
            .await
            .map_err(|e| e.to_string())?;
        Ok(id.into())
    }
    async fn success(&self, decision: &LaunchPolicyDecision, target: &str) -> Result<(), String> {
        self.recorder.success(decision, target).await
    }
}

#[tokio::test]
async fn merge_agent_exiting_before_delivery_returns_releases_the_turn_immediately() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("exiting", "module").await;
    let b = f.child("waiting", "module").await;
    f.live_agent("exiting", &a).await;
    let service = StagePipelineService::with_agent(
        f.db.clone(),
        Arc::new(ExitsDuringMergeDelivery {
            database: f.db.clone(),
            recorder: f.agent.clone(),
        }),
    );
    service
        .start(
            &f.decision("exiting", "module"),
            a.to_string_lossy().into_owned(),
            None,
        )
        .await
        .unwrap();
    service
        .start(
            &f.decision("waiting", "module"),
            b.to_string_lossy().into_owned(),
            None,
        )
        .await
        .unwrap();
    service.complete("agent-exiting", true, None).await.unwrap();
    service.complete("agent-waiting", true, None).await.unwrap();
    assert!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .any(|(id, prompt)| id == "waiting" && prompt.contains("Merge step")),
        "the next waiter must acquire immediately, without a recovery sweep"
    );
}

struct Clock(std::sync::Mutex<chrono::DateTime<chrono::Utc>>);
impl ticketry_agent_execution::StagePipelineClock for Clock {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        *self.0.lock().unwrap()
    }
}
struct CleanupRefuses {
    recorder: Arc<Agent>,
}
#[async_trait]
impl StagePipelineAgent for CleanupRefuses {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        existing: Option<&str>,
        prompt: String,
        attempt: &str,
    ) -> Result<String, String> {
        self.recorder
            .deliver(decision, existing, prompt, attempt)
            .await
    }
    async fn terminate(&self, _: &str, _: &str) -> Result<(), String> {
        Err("terminal cleanup refused".into())
    }
    async fn success(&self, decision: &LaunchPolicyDecision, target: &str) -> Result<(), String> {
        self.recorder.success(decision, target).await
    }
}
#[tokio::test]
async fn retry_keeps_timeout_held_when_old_agent_cleanup_fails() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let path = f.child("cleanup", "module").await;
    f.live_agent("cleanup", &path).await;
    let clock = Arc::new(Clock(std::sync::Mutex::new(chrono::Utc::now())));
    let service = StagePipelineService::with_agent_and_clock(
        f.db.clone(),
        Arc::new(CleanupRefuses {
            recorder: f.agent.clone(),
        }),
        clock.clone(),
    );
    let run = service
        .start(
            &f.decision("cleanup", "module"),
            path.to_string_lossy().into_owned(),
            None,
        )
        .await
        .unwrap();
    service.complete("agent-cleanup", true, None).await.unwrap();
    for _ in 0..2 {
        service
            .complete("agent-cleanup", false, Some("failed".into()))
            .await
            .unwrap();
    }
    *clock.0.lock().unwrap() += chrono::Duration::minutes(30);
    assert!(!service.reconcile().await.is_empty());
    assert_eq!(service.get(&run.id).await.unwrap().status, "held");
    let deliveries = f.agent.deliveries.lock().unwrap().len();
    let refused = service.retry(&run.id).await;
    assert!(
        refused.is_err(),
        "cleanup failure must refuse a fresh budget: {refused:?}"
    );
    assert_eq!(service.get(&run.id).await.unwrap().status, "held");
    assert_eq!(f.agent.deliveries.lock().unwrap().len(), deliveries);
    assert!(path.exists());
}

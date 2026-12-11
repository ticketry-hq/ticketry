//! A failed terminal cleanup can pause its child, never its module's queue.
use super::stage_pipeline_fixture::{Agent, Fixture};
use async_trait::async_trait;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use ticketry_agent_execution::{StagePipelineAgent, StagePipelineClock, StagePipelineService};
use ticketry_work_management::LaunchPolicyDecision;

struct Clock(Mutex<chrono::DateTime<chrono::Utc>>);
impl StagePipelineClock for Clock {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        *self.0.lock().unwrap()
    }
}
struct CleanupAgent {
    inner: Arc<Agent>,
    failing: AtomicBool,
}
#[async_trait]
impl StagePipelineAgent for CleanupAgent {
    async fn deliver(
        &self,
        d: &LaunchPolicyDecision,
        run: Option<&str>,
        prompt: String,
        id: &str,
    ) -> Result<String, String> {
        self.inner.deliver(d, run, prompt, id).await
    }
    async fn success(&self, d: &LaunchPolicyDecision, state: &str) -> Result<(), String> {
        self.inner.success(d, state).await
    }
    async fn terminate(&self, _: &str, _: &str) -> Result<(), String> {
        if self.failing.load(Ordering::SeqCst) {
            Err("terminal cleanup unavailable".into())
        } else {
            Ok(())
        }
    }
}

#[tokio::test]
async fn timeout_cleanup_failure_releases_waiter_and_retries_cleanup_without_extra_attempts() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("cleanup", "module").await;
    let b = f.child("waiter", "module").await;
    f.live_agent("cleanup", &a).await;
    f.live_agent("waiter", &b).await;
    let agent = Arc::new(CleanupAgent {
        inner: f.agent.clone(),
        failing: AtomicBool::new(true),
    });
    let clock = Arc::new(Clock(Mutex::new(chrono::Utc::now())));
    let service =
        StagePipelineService::with_agent_and_clock(f.db.clone(), agent.clone(), clock.clone());
    let ar = service
        .start(
            &f.decision("cleanup", "module"),
            a.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service
        .start(
            &f.decision("waiter", "module"),
            b.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service.complete("agent-cleanup", true, None).await.unwrap();
    service.complete("agent-waiter", true, None).await.unwrap();
    *clock.0.lock().unwrap() += chrono::Duration::minutes(30);
    assert!(
        !service.reconcile().await.is_empty(),
        "cleanup failure must be reported"
    );
    assert!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .any(|(id, p)| id == "waiter" && p.contains("Merge step")),
        "failed cleanup must release the module turn"
    );
    assert!(!service.reconcile().await.is_empty());
    assert!(
        service.advance(&ar.id).await.is_err(),
        "direct advancement must also wait for terminal cleanup"
    );
    assert_eq!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, p)| id == "cleanup" && p.contains("Merge step"))
            .count(),
        1,
        "cleanup failure must not launch another attempt"
    );
    agent.failing.store(false, Ordering::SeqCst);
    service.complete("agent-waiter", true, None).await.unwrap();
    assert!(service.reconcile().await.is_empty());
    assert!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .any(|(id, p)| id == "cleanup" && p.contains("attempt 2 of 3")),
        "one timeout, one fresh attempt after cleanup succeeds"
    );
}

#[tokio::test]
async fn startup_cleanup_failure_releases_turn_and_preserves_interrupted_attempt() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::{merge_turn, stage_pipeline_step_attempt};
    let f = Fixture::new().await;
    let a = f.child("restartcleanup", "module").await;
    let b = f.child("restartwaiter", "module").await;
    f.live_agent("restartcleanup", &a).await;
    f.live_agent("restartwaiter", &b).await;
    let agent = Arc::new(CleanupAgent {
        inner: f.agent.clone(),
        failing: AtomicBool::new(true),
    });
    let service = StagePipelineService::with_agent(f.db.clone(), agent.clone());
    service
        .start(
            &f.decision("restartcleanup", "module"),
            a.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service
        .start(
            &f.decision("restartwaiter", "module"),
            b.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service
        .complete("agent-restartcleanup", true, None)
        .await
        .unwrap();
    service
        .complete("agent-restartwaiter", true, None)
        .await
        .unwrap();
    assert!(!service.reconcile_startup().await.is_empty());
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder,merge_turn,mutation:false);
    seaography::register_entity!(builder,stage_pipeline_step_attempt,mutation:false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response=schema.execute("{ mergeTurns { nodes { status } } stagePipelineStepAttempts { nodes { status stepKind attemptNumber } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let evidence = serde_json::to_value(response.data).unwrap();
    assert!(
        evidence["mergeTurns"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["status"] != "holding"),
        "cleanup failure must release the restarted holder: {evidence}"
    );
    assert!(evidence["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["stepKind"] == "merge"
            && r["status"] == "interrupted"
            && r["attemptNumber"] == 1));
    assert!(!service.reconcile().await.is_empty());
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .iter()
        .any(|(id, p)| id == "restartwaiter" && p.contains("Merge step")));
    agent.failing.store(false, Ordering::SeqCst);
    service
        .complete("agent-restartwaiter", true, None)
        .await
        .unwrap();
    assert!(service.reconcile().await.is_empty());
    assert!(service.reconcile().await.is_empty());
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .iter()
        .any(|(id, p)| id == "restartcleanup" && p.contains("Merge step (attempt 1 of 3")));
}

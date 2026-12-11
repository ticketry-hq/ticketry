//! Completed success holds retain evidence across an earlier Merge retry.
#[path = "post_integration_success_fixture.rs"]
mod fixture;
use fixture::*;
use sea_orm::EntityTrait;
use std::sync::Arc;
use ticketry_agent_execution::{execute_launch_delivery, StagePipelineService};
use ticketry_entities::agent_run;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, CallerScope};

#[tokio::test]
async fn success_hold_after_exhausted_merge_retry_recovers_without_checkout_or_replayed_steps() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let (f, id) = RecoveryFixture::after_merge_retry("").await;
    let held = f.service.get(&id).await.unwrap();
    let evidence = f.evidence().await;
    let deliveries = f.provider.deliveries.lock().unwrap().len();
    f.cleanup().await;
    f.repair_edge(true).await;
    let service = StagePipelineService::with_agent(
        f.db.clone(),
        Arc::new(WorkflowAgent {
            db: f.db.clone(),
            provider: f.provider.clone(),
        }),
    );
    let recovered = service
        .retry(&id)
        .await
        .expect("final success recovery must retain passed steps from earlier retry runs");
    assert_eq!(recovered.id, id);
    assert_eq!(recovered.status, "succeeded");
    assert_eq!(recovered.pipeline_snapshot, held.pipeline_snapshot);
    assert_eq!(recovered.launch_configuration, held.launch_configuration);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), deliveries);
    assert_eq!(f.evidence().await, evidence);
}

#[tokio::test]
async fn run_item_after_exhausted_merge_retry_adds_in_shared_checkout_after_cleanup() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let (f, id) = RecoveryFixture::after_merge_retry("").await;
    let evidence = f.evidence().await;
    let deliveries = f.provider.deliveries.lock().unwrap().len();
    let held = f.service.get(&id).await.unwrap();
    f.cleanup().await;
    let mut decision = super::post_integration_handoff::decision(TASK, &f.repo);
    decision.decision_id = "added-after-retried-merge".into();
    decision.idempotency_key = "request-added-after-retried-merge".into();
    decision.caller_scope = CallerScope::Interactive;
    decision.pipeline.as_mut().unwrap().steps.truncate(1);
    let decision = record(&f.db, &decision).await.unwrap();
    let runtime = Arc::new(super::post_integration_handoff::ProviderBoundary::default());
    let launch = TerminalLaunchService::new(f.db.clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(f.db.clone(), runtime.clone());
    let deliver = || execute_launch_delivery(&f.db, &launch, &cleanup, &decision);
    let started = deliver().await.unwrap();
    let row = agent_run::Entity::find_by_id(&started.agent_run_id)
        .one(&f.db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.cwd.as_deref(), f.repo.to_str());
    assert!(!row.workflow_chat);
    assert_eq!(f.service.get(&id).await.unwrap(), held);
    assert_eq!(f.evidence().await, evidence);

    f.repair_edge(true).await;
    let recovered = f.service.retry(&id).await.unwrap();
    assert_eq!(recovered.id, id);
    assert_eq!(recovered.status, "succeeded");
    assert_eq!(deliver().await.unwrap().agent_run_id, started.agent_run_id);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), deliveries);
    assert_eq!(runtime.0.lock().unwrap().as_slice(), [started.agent_run_id]);
    assert_eq!(f.evidence().await, evidence);
}

//! Real Shell execution through the public service survives caller deadlines.
use super::stage_pipeline_fixture::Fixture;
use std::time::Duration;
use ticketry_agent_execution::StagePipelineService;

#[tokio::test]
async fn shell_advancement_survives_deadline_and_recomposition() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let path = f.child("shell_deadline", "module").await;
    let mut decision = f.decision("shell_deadline", "module");
    let steps = &mut decision.pipeline.as_mut().unwrap().steps;
    steps.swap(0, 1);
    steps.pop();
    steps[0].command =
        Some("printf started > started; sleep 0.4; printf completed > completed".into());
    steps[0].timeout_seconds = Some(5);
    assert!(tokio::time::timeout(
        Duration::from_millis(150),
        f.service
            .start(&decision, path.to_string_lossy().into_owned(), None)
    )
    .await
    .is_err());
    assert!(path.join("started").exists());
    let recomposed = StagePipelineService::with_agent(f.db.clone(), f.agent.clone());
    for _ in 0..3 {
        // Every pass deadline is shorter than the real check.
        let _ = tokio::time::timeout(Duration::from_millis(100), recomposed.reconcile()).await;
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if f.agent.deliveries.lock().unwrap().len() == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("Shell must advance automatically to its Agent");
    assert!(path.join("completed").exists());
    assert!(recomposed.reconcile_startup().await.is_empty());
    assert_eq!(f.agent.deliveries.lock().unwrap().len(), 1);
}

#[test]
fn shell_restart_retries_interrupted_check_without_spending_budget() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (f, path) = runtime.block_on(async {
        let f = Fixture::new().await;
        let path = f.child("shell_restart", "module").await;
        let mut decision = f.decision("shell_restart", "module");
        let steps = &mut decision.pipeline.as_mut().unwrap().steps;
        steps.swap(0, 1);
        steps.pop();
        steps[0].command = Some("if [ ! -f started ]; then printf started > started; (sleep 0.6; printf leaked > leaked) & wait; else printf completed > completed; fi".into());
        steps[0].timeout_seconds = Some(5);
        assert!(tokio::time::timeout(Duration::from_millis(150), f.service.start(&decision, path.to_string_lossy().into_owned(), None)).await.is_err());
        assert!(path.join("started").exists());
        (f, path)
    });
    // Dropping the runtime models the application process losing all workers.
    drop(runtime);
    std::thread::sleep(Duration::from_millis(650));
    assert!(
        !path.join("leaked").exists(),
        "cancelled Shell descendants must be killed"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let recomposed = StagePipelineService::with_agent(f.db.clone(), f.agent.clone());
        assert!(recomposed.reconcile_startup().await.is_empty());
        assert!(recomposed.reconcile().await.is_empty());
        assert!(path.join("completed").exists());
        assert_eq!(f.agent.deliveries.lock().unwrap().len(), 1);
        // Generated attempt records are the public pipeline progress read contract.
        use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
        use ticketry_entities::stage_pipeline_step_attempt as attempt;
        let rows = attempt::Entity::find()
            .filter(attempt::Column::StepKind.eq("shell"))
            .all(&f.db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.attempt_number == 1));
        assert!(rows.iter().any(|row| row.status == "interrupted"));
        assert!(rows.iter().any(|row| row.status == "passed"
            && row.exit_code == Some(0)
            && row.merge_phase.is_none()));
    });
}

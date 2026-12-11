//! A merge the pipeline held: retrying it, and a run item that supersedes it.
use super::stage_pipeline_fixture::Fixture;

#[tokio::test]
async fn retry_held_merge_keeps_checkout_and_restores_three_attempt_budget() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let path = f.child("retry", "module").await;
    let initial = f
        .service
        .start(
            &f.decision("retry", "module"),
            path.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    f.service.complete("agent-retry", true, None).await.unwrap();
    for _ in 0..3 {
        f.service
            .complete("agent-retry", false, Some("needs another try".into()))
            .await
            .unwrap();
    }
    assert_eq!(f.service.get(&initial.id).await.unwrap().status, "held");
    let resumed = f.service.retry(&initial.id).await.unwrap();
    assert_ne!(resumed.id, initial.id);
    assert_eq!(resumed.worktree_id, initial.worktree_id);
    assert_eq!(resumed.checkout_path, initial.checkout_path);
    assert_eq!(resumed.current_step_index, 2);
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .1
        .contains("attempt 1 of 3"));
    assert_eq!(
        f.service.get(&initial.id).await.unwrap().status,
        "cancelled"
    );
    assert_eq!(
        f.service
            .complete("agent-retry", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
}

#[tokio::test]
async fn run_item_supersedes_held_pipeline_in_the_retained_run_worktree() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let path = f.child("restart", "module").await;
    let initial = f
        .service
        .start(
            &f.decision("restart", "module"),
            path.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    f.service
        .complete("agent-restart", true, None)
        .await
        .unwrap();
    for _ in 0..3 {
        f.service
            .complete("agent-restart", false, Some("failed".into()))
            .await
            .unwrap();
    }
    let mut decision = f.decision("restart", "module");
    decision.decision_id = "restart-decision".into();
    let restarted = f
        .service
        .start(&decision, path.to_str().unwrap().into(), None)
        .await
        .unwrap();
    assert_eq!(restarted.worktree_id, initial.worktree_id);
    assert_eq!(restarted.checkout_path, initial.checkout_path);
    assert_eq!(restarted.current_step_index, 0);
    assert_eq!(
        f.service.get(&initial.id).await.unwrap().status,
        "cancelled"
    );
    f.service
        .complete("agent-restart", true, None)
        .await
        .unwrap();
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .1
        .contains("Merge step (attempt 1 of 3"));
}

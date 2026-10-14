use super::*;
use sea_orm::IntoActiveModel;

// Each repository is integrated independently; only its authoritative records
// are combined into the service's shared application database.
async fn pair() -> (Fixture, Fixture) {
    let first = Fixture::new().await;
    let second = Fixture::new().await;
    first.integrated().await;
    second.integrated().await;
    let mut row = worktree::Entity::find_by_id("run")
        .one(&second.database)
        .await
        .unwrap()
        .unwrap()
        .into_active_model();
    row.id = Set("run-b".into());
    row.task_id = Set("task-b".into());
    worktree::Entity::insert(row)
        .exec(&first.database)
        .await
        .unwrap();
    let mut pipeline = stage_pipeline_run::Entity::find_by_id("pipeline")
        .one(&second.database)
        .await
        .unwrap()
        .unwrap()
        .into_active_model();
    pipeline.id = Set("pipeline-b".into());
    pipeline.worktree_id = Set(Some("run-b".into()));
    pipeline.issue_id = Set("task-b".into());
    stage_pipeline_run::Entity::insert(pipeline)
        .exec(&first.database)
        .await
        .unwrap();
    let mut attempt = stage_pipeline_step_attempt::Entity::find_by_id("attempt")
        .one(&second.database)
        .await
        .unwrap()
        .unwrap()
        .into_active_model();
    attempt.id = Set("attempt-b".into());
    attempt.pipeline_run_id = Set("pipeline-b".into());
    stage_pipeline_step_attempt::Entity::insert(attempt)
        .exec(&first.database)
        .await
        .unwrap();
    (first, second)
}

async fn assert_second_removed(first: &Fixture, second: &Fixture) {
    assert!(
        !second.child.exists(),
        "unrelated repository checkout must be removed"
    );
    assert_eq!(git(&second.repo, &["branch", "--list", "child"]), "");
    assert!(worktree::Entity::find_by_id("run-b")
        .one(&first.database)
        .await
        .unwrap()
        .is_none());
    assert!(
        worktree::Entity::find_by_id("run")
            .one(&first.database)
            .await
            .unwrap()
            .is_some(),
        "failed subject must remain recoverable"
    );
}

#[tokio::test]
async fn missing_repository_does_not_block_unrelated_integrated_cleanup() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let (first, second) = pair().await;
    std::fs::rename(&first.repo, first._directory.path().join("unavailable")).unwrap();
    let error = first.discard().sweep_integrated().await.unwrap_err();
    assert_second_removed(&first, &second).await;
    assert!(first.child.exists());
    assert!(error.to_string().contains("registry"), "{error}");
    assert!(error.to_string().contains("removed 1 worktrees"), "{error}");
    assert!(
        error.to_string().contains("run [worktree_git_unavailable]"),
        "{error}"
    );
    assert!(!error
        .to_string()
        .contains(first._directory.path().to_str().unwrap()));
}

#[tokio::test]
async fn settlement_failure_does_not_block_unrelated_integrated_cleanup() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let (first, second) = pair().await;
    first.database.execute_unprepared("CREATE TRIGGER retain_first BEFORE DELETE ON worktrees WHEN OLD.id='run' BEGIN SELECT RAISE(FAIL, 'subject settlement refused'); END").await.unwrap();
    let error = first.discard().sweep_integrated().await.unwrap_err();
    assert_second_removed(&first, &second).await;
    assert!(error.to_string().contains("removed 1 worktrees"), "{error}");
    assert!(
        error
            .to_string()
            .contains("run [worktree_discard_storage_failed]"),
        "{error}"
    );
    // Failed settlement leaves the subject indexed even after Git effects.
    // Once storage permits settlement, a later pass finishes that subject.
    first
        .database
        .execute_unprepared("DROP TRIGGER retain_first")
        .await
        .unwrap();
    first.discard().sweep_integrated().await.unwrap();
    assert!(worktree::Entity::find_by_id("run")
        .one(&first.database)
        .await
        .unwrap()
        .is_none());
}

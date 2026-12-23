use super::*;

#[tokio::test]
async fn recovery_adopts_applied_git_effect_once_without_redoing_merge() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    let operation = "00000000-0000-0000-0000-000000000020";
    let first = fixture
        .service
        .integrate(operation, &verified)
        .await
        .unwrap();
    let recovered = fixture
        .service
        .recover(operation, "run", &fixture.base)
        .await
        .unwrap();
    assert_eq!(recovered, Some(first.clone()));
    assert_eq!(
        fixture
            .service
            .recover(operation, "run", &fixture.base)
            .await
            .unwrap(),
        Some(first)
    );
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "2");
}

async fn abandoned_integration(fixture: &Fixture) -> String {
    use sea_orm::ActiveModelTrait;
    use ticketry_workspace_runtime::{
        WorkspaceOperationIntent, WorkspaceOperationJournal, WorkspaceOperationKind,
    };
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    let original = "00000000-0000-0000-0000-000000000021";
    fixture
        .service
        .integrate(original, &verified)
        .await
        .unwrap();
    let journal = WorkspaceOperationJournal::new(fixture.database.clone());
    let template = journal.find(original).await.unwrap().unwrap();
    git(&fixture.repo, &["reset", "--hard", &fixture.base]);
    git(
        &fixture.repo,
        &["update-ref", "refs/heads/main", &fixture.base],
    );
    let mut row: worktree::ActiveModel = worktree::Entity::find_by_id("run")
        .one(&fixture.database)
        .await
        .unwrap()
        .unwrap()
        .into();
    row.status = Set("active".into());
    row.update(&fixture.database).await.unwrap();
    let operation = "00000000-0000-0000-0000-000000000022";
    journal
        .prepare(WorkspaceOperationIntent {
            operation_id: operation.into(),
            kind: WorkspaceOperationKind::WorktreeMerge,
            intent_version: template.intent_version,
            resource_key: template.resource_key.clone(),
            payload: template.intent_payload().unwrap(),
        })
        .await
        .unwrap();
    operation.into()
}

#[tokio::test]
async fn recovery_probes_git_before_adopting_an_unsettled_integration() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let operation = abandoned_integration(&fixture).await;
    ticketry_workspace_runtime::WorkspaceOperationJournal::new(fixture.database.clone())
        .claim(&operation, "crashed-process", 120)
        .await
        .unwrap();
    git(&fixture.repo, &["merge", "--ff-only", "child"]);
    let result = fixture
        .service
        .recover(&operation, "run", &fixture.base)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        result.integrated_range,
        format!(
            "{}..{}",
            fixture.base,
            git(&fixture.child, &["rev-parse", "HEAD"])
        )
    );
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "2");
}

#[tokio::test]
async fn recovery_retires_unapplied_intent_without_changing_git() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    use ticketry_workspace_runtime::WorkspaceOperationJournal;
    let fixture = Fixture::new().await;
    let operation = abandoned_integration(&fixture).await;
    assert_eq!(
        fixture
            .service
            .recover(&operation, "run", &fixture.base)
            .await
            .unwrap(),
        None
    );
    assert_eq!(git(&fixture.repo, &["rev-parse", "main"]), fixture.base);
    let journal = WorkspaceOperationJournal::new(fixture.database.clone());
    assert_eq!(
        journal.find(&operation).await.unwrap().unwrap().state,
        "failed"
    );
}

#[tokio::test]
async fn workspace_startup_does_not_replay_an_unapplied_pipeline_integration() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    use ticketry_workspace_runtime::WorktreeChangesService;
    let fixture = Fixture::new().await;
    abandoned_integration(&fixture).await;
    WorktreeChangesService::from_status(WorktreeStatusService::new(fixture.database.clone()))
        .merge_reconciler()
        .reconcile()
        .await
        .unwrap();
    assert_eq!(git(&fixture.repo, &["rev-parse", "main"]), fixture.base);
}

#[tokio::test]
async fn unchecked_out_base_integration_persists_immutable_recovery_intent() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    use ticketry_workspace_runtime::WorkspaceOperationJournal;
    let fixture = Fixture::new().await;
    git(&fixture.repo, &["checkout", "--detach"]);
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    let operation = "00000000-0000-0000-0000-000000000023";
    fixture
        .service
        .integrate(operation, &verified)
        .await
        .unwrap();
    let journal = WorkspaceOperationJournal::new(fixture.database.clone());
    let record = journal.find(operation).await.unwrap();
    assert!(
        record.is_some(),
        "CAS integration must retain the original child tip before modifying the ref"
    );
    assert_eq!(
        record.unwrap().intent_payload().unwrap()["sourceCommit"],
        verified.child_tip
    );
}

#[tokio::test]
async fn recovery_probes_unchecked_out_base_after_cas_before_settlement() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    git(&fixture.repo, &["checkout", "--detach"]);
    let operation = abandoned_integration(&fixture).await;
    let child_tip = git(&fixture.child, &["rev-parse", "HEAD"]);
    git(
        &fixture.repo,
        &["update-ref", "refs/heads/main", &child_tip, &fixture.base],
    );
    let recovered = fixture
        .service
        .recover(&operation, "run", &fixture.base)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.child_tip, child_tip);
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "2");
}

#[tokio::test]
async fn recovery_releases_unapplied_turn_when_owner_dirties_the_base() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let operation = abandoned_integration(&fixture).await;
    std::fs::write(fixture.repo.join("base"), "owner edit").unwrap();
    assert_eq!(
        fixture
            .service
            .recover(&operation, "run", &fixture.base)
            .await
            .unwrap(),
        None
    );
    assert_eq!(git(&fixture.repo, &["rev-parse", "main"]), fixture.base);
    assert_eq!(
        std::fs::read_to_string(fixture.repo.join("base")).unwrap(),
        "owner edit"
    );
}

#[tokio::test]
async fn recovery_adopts_applied_effect_while_owner_rebases_the_base() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let operation = abandoned_integration(&fixture).await;
    let child_tip = git(&fixture.child, &["rev-parse", "HEAD"]);
    git(&fixture.repo, &["merge", "--ff-only", "child"]);
    git(
        &fixture.repo,
        &["checkout", "-b", "owner-base", &fixture.base],
    );
    std::fs::write(fixture.repo.join("change"), "owner version").unwrap();
    git(&fixture.repo, &["add", "change"]);
    git(&fixture.repo, &["commit", "-m", "owner base"]);
    git(&fixture.repo, &["checkout", "main"]);
    let conflict = Command::new("git")
        .arg("-C")
        .arg(&fixture.repo)
        .args(["rebase", "owner-base"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    let recovered = fixture
        .service
        .recover(&operation, "run", &fixture.base)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.child_tip, child_tip);
    git(&fixture.repo, &["rebase", "--abort"]);
}

#[tokio::test]
async fn applied_git_and_journal_survive_metadata_failure_until_repair() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    fixture.database.execute_unprepared("CREATE TRIGGER refuse_integrated_metadata BEFORE UPDATE OF status ON worktrees WHEN NEW.status='integrated' BEGIN SELECT RAISE(ABORT, 'fixture metadata unavailable'); END").await.unwrap();
    let operation = "00000000-0000-0000-0000-000000000024";
    let error = fixture
        .service
        .integrate(operation, &verified)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "worktree_changes_storage_failed");
    assert_eq!(
        git(&fixture.repo, &["rev-parse", "main"]),
        verified.child_tip
    );
    let journal =
        ticketry_workspace_runtime::WorkspaceOperationJournal::new(fixture.database.clone());
    assert_eq!(
        journal.find(operation).await.unwrap().unwrap().state,
        "applied"
    );
    assert_eq!(
        fixture
            .service
            .recover(operation, "run", &fixture.base)
            .await
            .unwrap_err()
            .code_str(),
        "worktree_changes_storage_failed"
    );
    fixture
        .database
        .execute_unprepared("DROP TRIGGER refuse_integrated_metadata")
        .await
        .unwrap();
    let result = fixture
        .service
        .recover(operation, "run", &fixture.base)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.child_tip, verified.child_tip);
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "2");
}

#[tokio::test]
async fn already_landed_adoption_recovers_the_original_tip_after_a_new_child_commit() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    git(&fixture.repo, &["merge", "--ff-only", "child"]);
    let operation = "00000000-0000-0000-0000-000000000025";
    fixture
        .service
        .integrate(operation, &verified)
        .await
        .unwrap();
    std::fs::write(fixture.child.join("later"), "retained user work").unwrap();
    git(&fixture.child, &["add", "later"]);
    git(&fixture.child, &["commit", "-m", "later user work"]);
    let recovered = fixture
        .service
        .recover(operation, "run", &fixture.base)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.child_tip, verified.child_tip);
    assert_ne!(
        recovered.child_tip,
        git(&fixture.child, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        git(&fixture.repo, &["rev-parse", "main"]),
        verified.child_tip
    );
    assert!(fixture.child.join("later").exists());
}

#[tokio::test]
async fn integrated_without_a_journal_retains_uncertain_new_child_work() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    git(&fixture.repo, &["merge", "--ff-only", "child"]);
    fixture
        .database
        .execute_unprepared("UPDATE worktrees SET status='integrated'")
        .await
        .unwrap();
    std::fs::write(fixture.child.join("later"), "retained user work").unwrap();
    git(&fixture.child, &["add", "later"]);
    git(&fixture.child, &["commit", "-m", "later user work"]);
    let error = fixture
        .service
        .recover("absent-operation", "run", &fixture.base)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_recovery_uncertain");
    assert!(fixture.child.join("later").exists());
    assert!(!git(&fixture.repo, &["branch", "--list", "child"]).is_empty());
}

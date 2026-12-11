use super::*;

#[tokio::test]
async fn a_run_worktree_is_child_owned_and_cuts_the_shared_ancestors_committed_head() {
    use ticketry_workspace_runtime::{
        RepositoryLocks, WorkspaceOperationJournal, WorktreeCreateService,
    };
    let fixture = fixture().await;
    let parent = fixture
        .created(PARENT_TASK, &uuid::Uuid::new_v4().to_string())
        .await;
    let shared = PathBuf::from(parent["path"].as_str().unwrap());
    write(&shared.join("ancestor.md"), "ancestor commit\n");
    git(&["add", "."], &shared);
    git(&["commit", "-m", "ancestor progress"], &shared);
    let ancestor_head = git(&["rev-parse", "HEAD"], &shared);
    write(&shared.join("dirty.md"), "uncommitted\n");
    let database = fixture.database().await;
    let service = WorktreeCreateService::new(
        database.clone(),
        WorkspaceOperationJournal::new(database),
        None,
        RepositoryLocks::default(),
    );
    let operation = uuid::Uuid::new_v4().to_string();
    // Run worktrees are a core-edition capability; Pocock refuses the claim
    // and leaves only the shared ancestor's checkout.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        let Err(refused) = service.create_run(CHILD_TASK, &operation).await else {
            panic!("Pocock refuses a run worktree");
        };
        assert_eq!(
            refused.code(),
            ticketry_workspace_runtime::WorktreeCreateErrorCode::OperationInvalid
        );
        assert_eq!(fixture.rows().await.len(), 1);
        return;
    }
    let answer = service
        .create_run(CHILD_TASK, &operation)
        .await
        .expect("create child run worktree");
    assert!(answer.base_dirty);
    assert_eq!(
        answer.status.branch.as_deref(),
        Some("wt/CODIN-882-child-task")
    );
    assert_eq!(
        answer.status.base_branch.as_deref(),
        Some("wt/CODIN-881-parent-story")
    );
    assert_eq!(answer.status.ephemeral, true);
    assert!(!answer.status.is_shared);
    let checkout = PathBuf::from(answer.status.path.as_ref().unwrap());
    assert_eq!(
        checkout,
        fixture.checkout(&fixture.repository_root, "CODIN-882-child-task")
    );
    assert_eq!(git(&["rev-parse", "HEAD"], &checkout), ancestor_head);
    assert!(!checkout.join("dirty.md").exists());
    let again = service
        .create_run(CHILD_TASK, &operation)
        .await
        .expect("replay child claim");
    assert_eq!(again.status.path, answer.status.path);
    assert_eq!(fixture.rows().await.len(), 2);
}

#[tokio::test]
async fn a_crashed_run_creation_recovers_one_child_checkout_and_retains_its_original_base() {
    // Run worktrees are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    use ticketry_workspace_runtime::{
        RepositoryLocks, WorkspaceOperationIntent, WorkspaceOperationJournal,
        WorkspaceOperationKind, WorktreeCreateService,
    };
    let fixture = fixture().await;
    let database = fixture.database().await;
    let journal = WorkspaceOperationJournal::new(database.clone());
    let operation = uuid::Uuid::new_v4().to_string();
    journal
        .prepare(WorkspaceOperationIntent {
            operation_id: operation.clone(),
            kind: WorkspaceOperationKind::WorktreeCreate,
            intent_version: 2,
            resource_key: format!("worktree/{CHILD_TASK}"),
            payload: serde_json::json!({
                "taskId": CHILD_TASK,
                "ephemeral": true,
                "branch": "wt/CODIN-882-child-task",
                "checkoutName": "CODIN-882-child-task",
                "repositoryDigest": repository_digest(&fixture.repository_root),
                "baseRef": "main",
                "baseCommit": fixture.base_commit,
            }),
        })
        .await
        .expect("persist campaign claim intent");
    journal
        .claim(&operation, "crashed-worker", 120)
        .await
        .expect("claim before crash");
    let checkout = fixture.checkout(&fixture.repository_root, "CODIN-882-child-task");
    std::fs::create_dir_all(checkout.parent().unwrap()).unwrap();
    git(
        &[
            "worktree",
            "add",
            "-b",
            "wt/CODIN-882-child-task",
            &checkout.display().to_string(),
            &fixture.base_commit,
        ],
        &fixture.repository_root,
    );
    git(&["switch", "-c", "later-base"], &fixture.repository_root);
    write(&fixture.repository_root.join("later.md"), "later commit\n");
    git(&["add", "."], &fixture.repository_root);
    git(&["commit", "-m", "later base"], &fixture.repository_root);
    database.execute_unprepared("UPDATE workspace_operations SET lease_expires_at = '2000-01-01 00:00:00' WHERE state = 'leased'")
        .await.expect("simulate abandoned lease becoming eligible");
    let service = WorktreeCreateService::new(database, journal, None, RepositoryLocks::default());
    service
        .reconciler()
        .reconcile()
        .await
        .expect("recover abandoned create");
    let answer = service
        .create_run(CHILD_TASK, &operation)
        .await
        .expect("replay recovered claim");
    assert!(answer.status.ephemeral);
    assert_eq!(answer.status.base_branch.as_deref(), Some("main"));
    assert_eq!(
        answer.status.base_commit.as_deref(),
        Some(fixture.base_commit.as_str())
    );
    assert_eq!(fixture.rows().await.len(), 1);
    assert_eq!(git(&["rev-parse", "HEAD"], &checkout), fixture.base_commit);
    service
        .reconciler()
        .reconcile()
        .await
        .expect("repeat recovery");
    assert_eq!(fixture.rows().await.len(), 1);
    assert_eq!(fixture.operations().await.len(), 1);
}

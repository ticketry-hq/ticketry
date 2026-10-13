//! Scheduling, trust and checkout-placement acceptance at the campaign seam.
use super::*;

#[tokio::test]
async fn serial_and_lone_parallel_children_keep_the_module_checkout() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    let runtime = Arc::new(PlacementRuntime {
        database: Some(database.clone()),
        ..Default::default()
    });
    let service =
        service_with_terminal(&database, launch_service(database.clone(), runtime.clone()));
    let result = service
        .create_or_press(request(Some(ExecutionMode::Serial)))
        .await
        .unwrap();
    assert_eq!(task_ids(&result), [CHILD_A]);
    assert_eq!(scalar(&database, "SELECT COUNT(*) FROM worktrees").await, 0);
    assert_eq!(
        Path::new(&runtime.directories.lock().unwrap()[CHILD_A]),
        harness.data_directory().join("module-base")
    );
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    service
        .reset(TASK_ID, &GraphAccess::caller_roots(PROJECT_ID, [TASK_ID]))
        .await
        .unwrap();
    database.execute_unprepared(&format!("UPDATE worktracker_issue SET is_archived=1 WHERE id='{CHILD_A}'; UPDATE agent_runs SET ended_at='ended'; UPDATE agent_terminal_sessions SET terminated_at='ended'")).await.unwrap();
    let result = service
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(task_ids(&result), [CHILD_B]);
    assert_eq!(scalar(&database, "SELECT COUNT(*) FROM worktrees").await, 0);
    assert_eq!(
        Path::new(&runtime.directories.lock().unwrap()[CHILD_B]),
        harness.data_directory().join("module-base")
    );
}

#[tokio::test]
async fn a_lone_parallel_child_resumes_inherited_trust_after_checkout_creation() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
        "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{CHILD_A}','{BLOCKED}','{READY}')"
    ))
        .await
        .unwrap();
    // Model the crash boundary after journalled creation but before inherited
    // trust or terminal preparation; the original competing sibling is gone.
    let creator = ticketry_workspace_runtime::WorktreeCreateService::new(
        database.clone(),
        ticketry_workspace_runtime::WorkspaceOperationJournal::new(database.clone()),
        None,
        ticketry_workspace_runtime::RepositoryLocks::shared(),
    );
    let created = creator
        .create_run(CHILD_B, &uuid::Uuid::new_v4().to_string())
        .await
        .unwrap();
    let checkout = Path::new(created.status.path.as_ref().unwrap());
    let context = DirectoryTrustContext {
        directory: checkout,
        trust_file: None,
        executable: None,
    };
    assert!(matches!(
        provider_contract(Provider::Codex).inspect_directory_trust(context),
        DirectoryTrustInspection::ApprovalRequired(_)
    ));
    let runtime = Arc::new(PlacementRuntime {
        database: Some(database.clone()),
        ..Default::default()
    });
    let recomposed =
        service_with_terminal(&database, launch_service(database.clone(), runtime.clone()));
    let result = recomposed
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(task_ids(&result), [CHILD_B]);
    assert_eq!(
        Path::new(&runtime.directories.lock().unwrap()[CHILD_B]),
        checkout
    );
    assert!(
        matches!(
            provider_contract(Provider::Codex).inspect_directory_trust(context),
            DirectoryTrustInspection::Trusted
        ),
        "recomposed campaign must complete inherited trust on its existing checkout"
    );
    assert_eq!(scalar(&database, "SELECT COUNT(*) FROM worktrees").await, 1);
    assert_eq!(
        scalar(&database, "SELECT COUNT(*) FROM workspace_operations").await,
        1
    );
}

#[tokio::test]
async fn untrusted_parallel_module_rejects_the_child_before_any_git_effect() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    std::fs::remove_file(harness.data_directory().join("provider-state/config.toml")).unwrap();
    let repository = harness.data_directory().join("module-base");
    let before = git(&repository, &["worktree", "list", "--porcelain"]);
    let refusal = service(&database)
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap_err();
    assert_eq!(refusal.code_str(), "run_worktree_module_untrusted");
    assert_eq!(
        git(&repository, &["worktree", "list", "--porcelain"]),
        before
    );
    assert_eq!(scalar(&database, "SELECT COUNT(*) FROM worktrees").await, 0);
    assert_eq!(
        scalar(&database, "SELECT COUNT(*) FROM workspace_operations").await,
        0
    );
    assert_eq!(
        scalar(
            &database,
            &format!("SELECT COUNT(*) FROM agent_runs WHERE issue_id IN ('{CHILD_A}','{CHILD_B}')")
        )
        .await,
        0
    );
    let rejection = ticketry_work_management::rejections_for_work_item(&database, CHILD_A)
        .await
        .unwrap();
    assert_eq!(rejection.len(), 1);
    assert_eq!(rejection[0].code, "run_worktree_module_untrusted");
    assert!(rejection[0].message.contains("module-base"));
    trust(&repository);
    assert_eq!(
        service(&database)
            .create_or_press(request(Some(ExecutionMode::Parallel)))
            .await
            .unwrap()
            .launched
            .len(),
        2
    );
    assert!(
        ticketry_work_management::rejections_for_work_item(&database, CHILD_A)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_later_parallel_child_is_isolated_while_its_sibling_is_live() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database.execute_unprepared(&format!("UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}'); INSERT INTO worktracker_issue_blocked_by(from_issue_id,to_issue_id) VALUES ('{CHILD_B}','{EXTERNAL}')")).await.unwrap();
    let service = service(&database);
    let first = service
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A]);
    assert_eq!(scalar(&database, "SELECT COUNT(*) FROM worktrees").await, 0);
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id='{EXTERNAL}'"
        ))
        .await
        .unwrap();
    let later = service.advance(TASK_ID).await.unwrap();
    assert_eq!(
        later
            .launched
            .iter()
            .map(|child| child.task_id.as_str())
            .collect::<Vec<_>>(),
        [CHILD_B]
    );
    let view = WorktreeStatusService::new(database.clone())
        .status(CHILD_B)
        .await
        .unwrap();
    assert!(view.ephemeral);
    assert!(!view.is_shared);
    assert_eq!(view.branch.as_deref(), Some("wt/CODIN-9002-child-b"));
}

#[tokio::test]
async fn dirty_base_is_reported_and_uncommitted_changes_are_not_copied() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    let repository = harness.data_directory().join("module-base");
    std::fs::write(repository.join("fixture.txt"), "uncommitted change\n").unwrap();
    let result = service(&database)
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(result.dirty_base_task_ids, [CHILD_A, CHILD_B]);
    let status = WorktreeStatusService::new(database.clone());
    for child in [CHILD_A, CHILD_B] {
        let view = status.status(child).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(Path::new(view.path.as_ref().unwrap()).join("fixture.txt"))
                .unwrap(),
            "committed fixture\n"
        );
    }
}

#[tokio::test]
async fn review_run_worktrees_hold_blocked_siblings_until_integrated() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database.execute_unprepared(&format!("UPDATE worktracker_issue SET is_archived=1 WHERE id='{BLOCKED}'; INSERT INTO worktracker_issue_blocked_by(from_issue_id,to_issue_id) VALUES ('{CHILD_B}','{CHILD_A}')")).await.unwrap();
    let service = service(&database);
    let first = service
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A, READY]);
    database.execute_unprepared(&format!("UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id IN ('{CHILD_A}','{READY}'); UPDATE agent_runs SET ended_at='ended'; UPDATE agent_terminal_sessions SET terminated_at='ended'")).await.unwrap();
    assert!(service.advance(TASK_ID).await.unwrap().launched.is_empty());
    // The future Merge step owns this transition. Model the completed merge
    // as fixture state to verify the scheduling boundary independently.
    database
        .execute_unprepared(&format!(
            "UPDATE worktrees SET status='integrated' WHERE task_id='{CHILD_A}'"
        ))
        .await
        .unwrap();
    let result = service.advance(TASK_ID).await.unwrap();
    assert_eq!(
        result
            .launched
            .iter()
            .map(|child| child.task_id.as_str())
            .collect::<Vec<_>>(),
        [CHILD_B]
    );
    assert!(
        WorktreeStatusService::new(database.clone())
            .status(CHILD_B)
            .await
            .unwrap()
            .ephemeral
    );
}

#[tokio::test]
async fn archived_inactive_siblings_keep_later_parallel_children_isolated() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database.execute_unprepared(&format!(
        "UPDATE worktracker_issue SET is_archived=1 WHERE id='{BLOCKED}'; \
         INSERT INTO worktracker_issue_blocked_by(from_issue_id,to_issue_id) VALUES ('{CHILD_B}','{EXTERNAL}')"
    )).await.unwrap();
    let service = service(&database);
    let first = service
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A, READY]);
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{CHILD_A}','{READY}'); \
         UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id='{EXTERNAL}'; \
         UPDATE agent_runs SET ended_at='ended'; \
         UPDATE agent_terminal_sessions SET terminated_at='ended'"
        ))
        .await
        .unwrap();
    let later = service.advance(TASK_ID).await.unwrap();
    assert_eq!(
        later
            .launched
            .iter()
            .map(|child| child.task_id.as_str())
            .collect::<Vec<_>>(),
        [CHILD_B]
    );
    let status = WorktreeStatusService::new(database.clone())
        .status(CHILD_B)
        .await
        .unwrap();
    assert!(
        status.ephemeral,
        "archived sibling still owns an unintegrated run checkout"
    );
    assert!(!status.is_shared);
}

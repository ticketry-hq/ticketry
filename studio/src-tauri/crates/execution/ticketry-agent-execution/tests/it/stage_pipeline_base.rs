//! Base contention preserves interrupted budgets; moved tips consume failed Merge attempts.
use super::stage_pipeline_fixture::{git, Fixture};
use seaography::{Builder, BuilderContext};
use ticketry_entities::{merge_turn, stage_pipeline_step_attempt};

async fn evidence(f: &Fixture) -> serde_json::Value {
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    seaography::register_entity!(builder, merge_turn, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema.execute("{ stagePipelineStepAttempts { nodes { id stepKind status mergePhase attemptNumber requestedAt failureReason output integratedRange } } mergeTurns { nodes { stepAttemptId status } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    serde_json::to_value(response.data).unwrap()
}

#[tokio::test]
async fn dirty_base_blocks_without_budget_loss_and_clean_sweep_integrates() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("basechild", "module").await;
    let run = f
        .service
        .start(
            &f.decision("basechild", "module"),
            a.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(a.join("child"), "child").unwrap();
    git(&a, &["add", "."]);
    git(&a, &["commit", "-m", "child"]);
    std::fs::write(f.repo.join("owner-draft"), "dirty").unwrap();
    f.service
        .complete("agent-basechild", true, None)
        .await
        .unwrap();
    let blocked = evidence(&f).await;
    let rows = blocked["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap();
    let row = rows
        .iter()
        .find(|r| r["mergePhase"] == "blocked_on_base")
        .expect("dirty base must expose blocked_on_base");
    assert_eq!(row["status"], "interrupted");
    assert_eq!(row["attemptNumber"], 1);
    let requested = row["requestedAt"].clone();
    assert_eq!(
        f.agent.deliveries.lock().unwrap().len(),
        1,
        "blocked base must not deliver a Merge prompt"
    );
    std::fs::remove_file(f.repo.join("owner-draft")).unwrap();
    assert!(f.service.reconcile().await.is_empty());
    let queued = evidence(&f).await;
    assert!(queued["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["mergePhase"] == "rebasing"
            && r["attemptNumber"] == 1
            && r["requestedAt"] == requested));
    assert_eq!(
        f.service
            .complete("agent-basechild", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    assert_eq!(f.service.get(&run.id).await.unwrap().status, "succeeded");
    assert!(f.repo.join("child").exists());
}

#[tokio::test]
async fn three_base_advances_fail_merge_with_exact_feedback_and_hold_retained_checkout() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let child = f.child("advancebase", "module").await;
    let run = f
        .service
        .start(
            &f.decision("advancebase", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(child.join("child"), "child").unwrap();
    git(&child, &["add", "."]);
    git(&child, &["commit", "-m", "child"]);
    f.service
        .complete("agent-advancebase", true, None)
        .await
        .unwrap();

    for number in 1..=3 {
        // Model an agent rebasing to its granted turn, then a real owner commit
        // moving that shared base before Ticketry verifies the completion.
        git(&child, &["rebase", "main"]);
        let expected = git(&f.repo, &["rev-parse", "main"]);
        std::fs::write(f.repo.join("owner"), format!("owner {number}")).unwrap();
        git(&f.repo, &["add", "."]);
        git(&f.repo, &["commit", "-m", "owner advanced base"]);
        let actual = git(&f.repo, &["rev-parse", "main"]);
        let output =
            format!("the base advanced during your turn\nexpected: {expected}\nactual: {actual}");
        let completed = f
            .service
            .complete("agent-advancebase", true, None)
            .await
            .unwrap();
        let after = evidence(&f).await;
        let rows = after["stagePipelineStepAttempts"]["nodes"]
            .as_array()
            .unwrap();
        let failed = rows
            .iter()
            .find(|row| {
                row["stepKind"] == "merge"
                    && row["status"] == "failed"
                    && row["attemptNumber"] == number
            })
            .unwrap_or_else(|| panic!("base movement must fail attempt {number}: {after}"));
        assert_eq!(failed["failureReason"], "run_worktree_base_advanced");
        assert_eq!(failed["output"], output);
        assert!(
            !after["mergeTurns"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|turn| turn["stepAttemptId"] == failed["id"]),
            "failed Merge must release its turn: {after}"
        );
        assert_eq!(
            git(&f.repo, &["rev-parse", "main"]),
            actual,
            "failed verification must not integrate the child"
        );
        let deliveries = f.agent.deliveries.lock().unwrap().clone();
        if number < 3 {
            assert_eq!(completed.status, "running");
            let prompt = &deliveries.last().unwrap().1;
            assert!(
                prompt.contains(&format!("attempt {} of 3", number + 1)),
                "{prompt}"
            );
            assert!(
                prompt.contains(&output),
                "retry must deliver exact moved-base output: {prompt}"
            );
        } else {
            assert_eq!(completed.status, "held");
            assert_eq!(completed.held_reason.as_deref(), Some(output.as_str()));
            assert_eq!(deliveries.len(), 4, "exhaustion must not deliver attempt 4");
            assert!(after["mergeTurns"]["nodes"].as_array().unwrap().is_empty());
            let merges = rows
                .iter()
                .filter(|row| row["stepKind"] == "merge")
                .collect::<Vec<_>>();
            assert_eq!(merges.len(), 3, "exhaustion must not create attempt 4");
            assert!(merges.iter().all(|row| row["status"] == "failed"));
        }
    }
    let held = f.service.get(&run.id).await.unwrap();
    assert_eq!(held.status, "held");
    assert_eq!(held.checkout_path, child.to_str().unwrap());
    assert_eq!(held.worktree_id, run.worktree_id);
    assert!(
        child.join("child").exists(),
        "Held must retain the unintegrated checkout"
    );
    assert_eq!(
        git(&child, &["rev-parse", "HEAD"]),
        git(&f.repo, &["rev-parse", "advancebase"])
    );
    assert!(!f.repo.join("child").exists());
    assert!(f.agent.successes.lock().unwrap().is_empty());
    assert!(f.service.reconcile().await.is_empty());
    assert_eq!(f.service.get(&run.id).await.unwrap().status, "held");
    assert_eq!(f.agent.deliveries.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn moved_base_retry_rebases_and_integrates_on_attempt_two() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let child = f.child("rebaseretry", "module").await;
    let run = f
        .service
        .start(
            &f.decision("rebaseretry", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(child.join("child"), "child").unwrap();
    git(&child, &["add", "."]);
    git(&child, &["commit", "-m", "child"]);
    f.service
        .complete("agent-rebaseretry", true, None)
        .await
        .unwrap();
    std::fs::write(f.repo.join("owner"), "owner").unwrap();
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-m", "owner advanced base"]);
    let base = git(&f.repo, &["rev-parse", "main"]);
    f.service
        .complete("agent-rebaseretry", true, None)
        .await
        .unwrap();
    git(&child, &["rebase", "main"]);
    let tip = git(&child, &["rev-parse", "HEAD"]);
    assert_eq!(
        f.service
            .complete("agent-rebaseretry", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    assert_eq!(f.service.get(&run.id).await.unwrap().status, "succeeded");
    let after = evidence(&f).await;
    let merges = after["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["stepKind"] == "merge")
        .collect::<Vec<_>>();
    assert_eq!(merges.len(), 2);
    assert!(merges.iter().any(|row| row["status"] == "failed"
        && row["attemptNumber"] == 1
        && row["failureReason"] == "run_worktree_base_advanced"));
    assert!(merges.iter().any(|row| row["status"] == "passed"
        && row["attemptNumber"] == 2
        && row["integratedRange"] == format!("{base}..{tip}")));
    assert!(after["mergeTurns"]["nodes"].as_array().unwrap().is_empty());
    assert_eq!(git(&f.repo, &["rev-parse", "main"]), tip);
    assert!(f.repo.join("owner").exists());
    assert!(f.repo.join("child").exists());
    assert_eq!(
        f.agent.successes.lock().unwrap().as_slice(),
        &["rebaseretry"]
    );
}

#[tokio::test]
async fn applied_merge_metadata_failure_recovers_without_consuming_budget() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use sea_orm::ConnectionTrait;
    let f = Fixture::new().await;
    let child = f.child("metadata", "module").await;
    let base = git(&f.repo, &["rev-parse", "main"]);
    f.service
        .start(
            &f.decision("metadata", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(child.join("child"), "child").unwrap();
    git(&child, &["add", "."]);
    git(&child, &["commit", "-m", "child"]);
    let child_tip = git(&child, &["rev-parse", "HEAD"]);
    f.service
        .complete("agent-metadata", true, None)
        .await
        .unwrap();
    f.db.execute_unprepared("CREATE TRIGGER reject_integrated_metadata BEFORE UPDATE OF status ON worktrees WHEN NEW.status='integrated' BEGIN SELECT RAISE(ABORT, 'metadata temporarily unavailable'); END").await.unwrap();
    f.service
        .complete("agent-metadata", true, None)
        .await
        .unwrap();
    assert_eq!(git(&f.repo, &["rev-parse", "main"]), child_tip);
    let after = evidence(&f).await;
    let merges = after["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["stepKind"] == "merge")
        .collect::<Vec<_>>();
    assert!(
        merges
            .iter()
            .any(|row| row["status"] == "interrupted" && row["mergePhase"] == "integrating"),
        "metadata failure must retain original effect evidence: {after}"
    );
    assert!(merges.iter().all(|row| row["attemptNumber"] == 1));
    f.db.execute_unprepared("DROP TRIGGER reject_integrated_metadata")
        .await
        .unwrap();
    assert!(f.service.reconcile().await.is_empty());
    let recovered = evidence(&f).await;
    let integrated = recovered["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["mergePhase"] == "integrated")
        .collect::<Vec<_>>();
    assert_eq!(integrated.len(), 1);
    assert_eq!(
        integrated[0]["integratedRange"],
        format!("{base}..{child_tip}")
    );
    assert_eq!(f.agent.successes.lock().unwrap().as_slice(), &["metadata"]);
}

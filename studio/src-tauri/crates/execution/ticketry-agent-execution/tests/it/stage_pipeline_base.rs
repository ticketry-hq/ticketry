//! Dirty shared checkouts interrupt Merge without consuming an agent attempt.
use super::stage_pipeline_fixture::{git, Fixture};
use seaography::{Builder, BuilderContext};
use ticketry_entities::stage_pipeline_step_attempt;

async fn evidence(f: &Fixture) -> serde_json::Value {
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema.execute("{ stagePipelineStepAttempts { nodes { stepKind status mergePhase attemptNumber requestedAt failureReason integratedRange } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    serde_json::to_value(response.data).unwrap()
}

#[tokio::test]
async fn dirty_base_blocks_without_budget_loss_and_clean_sweep_integrates() {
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
async fn owner_advancing_base_interrupts_without_consuming_merge_budget() {
    let f = Fixture::new().await;
    let child = f.child("advancebase", "module").await;
    f.service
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
    std::fs::write(f.repo.join("owner"), "owner").unwrap();
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-m", "owner advanced base"]);
    f.service
        .complete("agent-advancebase", true, None)
        .await
        .unwrap();
    let after = evidence(&f).await;
    let merges = after["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["stepKind"] == "merge")
        .collect::<Vec<_>>();
    assert!(
        merges.iter().any(|row| row["status"] == "interrupted"),
        "base movement must interrupt: {after}"
    );
    assert!(
        merges.iter().all(|row| row["attemptNumber"] == 1),
        "owner contention cannot spend the failure budget: {after}"
    );
    git(&child, &["rebase", "main"]);
    assert_eq!(
        f.service
            .complete("agent-advancebase", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
}

#[tokio::test]
async fn applied_merge_metadata_failure_recovers_without_consuming_budget() {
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

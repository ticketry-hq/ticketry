//! Scripted agents cross the public service seam; all checkouts/checks/integration are real.
use super::stage_pipeline_fixture::{git, Fixture};

fn commit(path: &std::path::Path, file: &str, value: &str) {
    std::fs::write(path.join(file), value).unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-m", file]);
}

#[tokio::test]
async fn module_turn_waits_without_delivery_then_lands_linear_fast_forwards() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("a", "module").await;
    let b = f.child("b", "module").await;
    let base = git(&f.repo, &["rev-parse", "main"]);
    let ar = f
        .service
        .start(&f.decision("a", "module"), a.to_str().unwrap().into(), None)
        .await
        .unwrap();
    let br = f
        .service
        .start(&f.decision("b", "module"), b.to_str().unwrap().into(), None)
        .await
        .unwrap();
    commit(&a, "a.txt", "a");
    commit(&b, "b.txt", "b");
    f.service
        .complete("agent-a", true, Some("built A".into()))
        .await
        .unwrap();
    f.service
        .complete("agent-b", true, Some("built B".into()))
        .await
        .unwrap();
    let prompts = f.agent.deliveries.lock().unwrap().clone();
    assert_eq!(prompts.iter().filter(|(id, _)| id == "a").count(), 2);
    assert_eq!(
        prompts.iter().filter(|(id, _)| id == "b").count(),
        1,
        "waiting must not type Merge into B"
    );
    let prompt = &prompts
        .iter()
        .find(|(id, p)| id == "a" && p.contains("Merge"))
        .unwrap()
        .1;
    for required in [
        a.to_str().unwrap(),
        "main",
        base.as_str(),
        "git diff --quiet",
        "3",
    ] {
        assert!(
            prompt.contains(required),
            "Merge prompt lacks {required}: {prompt}"
        );
    }
    let integrated_a = f
        .service
        .complete("agent-a", true, Some("rebased A".into()))
        .await
        .unwrap();
    assert_eq!(integrated_a.status, "succeeded");
    let a_tip = git(&a, &["rev-parse", "HEAD"]);
    assert_eq!(git(&f.repo, &["rev-parse", "main"]), a_tip);
    f.service.advance(&br.id).await.unwrap();
    assert_eq!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| id == "b")
            .count(),
        2
    );
    git(&b, &["rebase", "main"]);
    assert_eq!(
        f.service
            .complete("agent-b", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    assert_eq!(
        git(&f.repo, &["rev-list", "--count", &format!("{base}..main")]),
        "2"
    );
    assert_eq!(
        git(&f.repo, &["rev-list", "--merges", &format!("{base}..main")]),
        ""
    );
    assert!(f.repo.join("a.txt").exists());
    assert!(f.repo.join("b.txt").exists());
    assert_eq!(f.service.get(&ar.id).await.unwrap().status, "succeeded");
}

#[tokio::test]
async fn three_dirty_failures_hold_and_release_turn_for_waiting_sibling() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("a", "module").await;
    let b = f.child("b", "module").await;
    let ar = f
        .service
        .start(&f.decision("a", "module"), a.to_str().unwrap().into(), None)
        .await
        .unwrap();
    let br = f
        .service
        .start(&f.decision("b", "module"), b.to_str().unwrap().into(), None)
        .await
        .unwrap();
    commit(&a, "a.txt", "a");
    commit(&b, "b.txt", "b");
    f.service.complete("agent-a", true, None).await.unwrap();
    f.service.complete("agent-b", true, None).await.unwrap();
    std::fs::write(a.join("uncommitted"), "dirty").unwrap();
    f.service.complete("agent-a", true, None).await.unwrap();
    f.service.advance(&br.id).await.unwrap();
    assert_eq!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| id == "b")
            .count(),
        2,
        "failure must release A's turn"
    );
    assert_eq!(
        f.service
            .complete("agent-b", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    f.service.advance(&ar.id).await.unwrap();
    let prompts = f.agent.deliveries.lock().unwrap().clone();
    assert!(
        prompts
            .iter()
            .any(|(id, p)| id == "a" && p.contains("?? uncommitted")),
        "exact Git output must return to agent"
    );
    f.service.complete("agent-a", true, None).await.unwrap();
    f.service.advance(&ar.id).await.unwrap();
    let held = f.service.complete("agent-a", true, None).await.unwrap();
    assert_eq!(held.status, "held");
    assert!(a.exists());
    assert_eq!(git(&a, &["branch", "--show-current"]), "a");
    assert!(git(&f.repo, &["branch", "--list", "a"]).contains("a"));
}

#[tokio::test]
async fn conflicting_child_rebases_and_resolves_on_second_merge_attempt() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("a", "module").await;
    f.service
        .start(&f.decision("a", "module"), a.to_str().unwrap().into(), None)
        .await
        .unwrap();
    commit(&a, "base", "child change\n");
    commit(&f.repo, "base", "parent change\n");
    f.service.complete("agent-a", true, None).await.unwrap();
    // The first Merge completion is not rebased. Its exact verifier result is
    // returned through the subsequent-step session delivery seam.
    f.service.complete("agent-a", true, None).await.unwrap();
    let prompts = f.agent.deliveries.lock().unwrap().clone();
    assert_eq!(prompts.iter().filter(|(id, _)| id == "a").count(), 3);
    let rebase = std::process::Command::new("git")
        .arg("-C")
        .arg(&a)
        .args(["rebase", "main"])
        .output()
        .unwrap();
    assert!(
        !rebase.status.success(),
        "fixture must produce a real Git conflict"
    );
    std::fs::write(a.join("base"), "parent change\nchild change\n").unwrap();
    git(&a, &["add", "base"]);
    let resolved = std::process::Command::new("git")
        .arg("-C")
        .arg(&a)
        .args(["rebase", "--continue"])
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(
        resolved.status.success(),
        "{}",
        String::from_utf8_lossy(&resolved.stderr)
    );
    let result = f
        .service
        .complete("agent-a", true, Some("resolved the rebase conflict".into()))
        .await
        .unwrap();
    assert_eq!(
        result.status,
        "succeeded",
        "resolved rebase must integrate; delivered feedback: {:?}",
        f.agent.deliveries.lock().unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(f.repo.join("base")).unwrap(),
        "parent change\nchild change\n"
    );
    assert_eq!(git(&f.repo, &["rev-list", "--merges", "main"]), "");
}

#[tokio::test]
async fn failed_merge_rerun_releases_waiter_and_retries_after_exact_check_feedback() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::stage_pipeline_step_attempt;

    let f = Fixture::new().await;
    let a = f.child("a", "module").await;
    let b = f.child("b", "module").await;
    // The permit is outside both Git checkouts: removing it changes the check
    // result without making either recorded checkout dirty.
    let permit = f._root.path().join("allow-merge-check");
    std::fs::write(&permit, "allowed").unwrap();
    let mut decision = f.decision("a", "module");
    let permit_path = permit.to_str().unwrap().replace('\'', "'\\''");
    decision.pipeline.as_mut().unwrap().steps[1].command = Some(format!(
        "if test -f '{permit_path}'; then exit 0; else printf 'merge check denied\\n'; exit 7; fi"
    ));
    let ar = f
        .service
        .start(&decision, a.to_str().unwrap().into(), None)
        .await
        .unwrap();
    let br = f
        .service
        .start(&f.decision("b", "module"), b.to_str().unwrap().into(), None)
        .await
        .unwrap();
    commit(&a, "a.txt", "a");
    commit(&b, "b.txt", "b");
    f.service.complete("agent-a", true, None).await.unwrap();
    f.service.complete("agent-b", true, None).await.unwrap();
    std::fs::remove_file(&permit).unwrap();
    let retry = f.service.complete("agent-a", true, None).await.unwrap();
    assert_eq!(retry.status, "running");

    // Read authoritative attempt evidence through its generated GraphQL graph.
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema.execute("{ stagePipelineStepAttempts { nodes { stepKind status exitCode output failureReason } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let evidence = serde_json::to_value(response.data).unwrap();
    assert!(
        evidence["stagePipelineStepAttempts"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["stepKind"] == "merge"
                && row["status"] == "failed"
                && row["exitCode"] == 7
                && row["output"] == "merge check denied\n"
                && row["failureReason"] == "exit_nonzero"),
        "missing exact check failure evidence: {evidence}"
    );

    f.service.advance(&br.id).await.unwrap();
    assert_eq!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| id == "b")
            .count(),
        2,
        "a failed rerun must release A's turn to B"
    );
    assert_eq!(
        f.service
            .complete("agent-b", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    std::fs::write(&permit, "allowed again").unwrap();
    f.service.advance(&ar.id).await.unwrap();
    assert!(
        f.agent
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .any(|(id, prompt)| id == "a"
                && prompt.contains("merge check denied\n")
                && prompt.contains("attempt 2 of 3")),
        "the retry must deliver the exact failure with its remaining budget"
    );
    git(&a, &["rebase", "main"]);
    assert_eq!(
        f.service
            .complete("agent-a", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
    assert!(f.repo.join("a.txt").exists());
    assert!(f.repo.join("b.txt").exists());
}

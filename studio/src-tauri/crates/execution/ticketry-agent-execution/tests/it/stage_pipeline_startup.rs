//! Startup recovery crosses public pipeline and generated-read seams.
use super::stage_pipeline_fixture::Fixture;
use ticketry_agent_execution::StagePipelineService;

#[tokio::test]
async fn recompose_unapplied_merge_preserves_queue_position_and_attempt_budget() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::stage_pipeline_step_attempt;
    let f = Fixture::new().await;
    let child = f.child("restart", "module").await;
    let run = f
        .service
        .start(
            &f.decision("restart", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    f.service
        .complete("agent-restart", true, None)
        .await
        .unwrap();
    async fn evidence(f: &Fixture) -> serde_json::Value {
        let context = Box::leak(Box::new(BuilderContext::default()));
        let mut builder = Builder::new(context, f.db.clone());
        seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
        let schema = builder
            .schema_builder()
            .data(f.db.clone())
            .finish()
            .unwrap();
        let response = schema.execute("{ stagePipelineStepAttempts { nodes { stepKind status mergePhase attemptNumber requestedAt } } }").await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        serde_json::to_value(response.data).unwrap()
    }
    let before = evidence(&f).await;
    let old = before["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mergePhase"] == "rebasing")
        .unwrap();
    let requested = old["requestedAt"].clone();
    let service = StagePipelineService::with_agent(f.db.clone(), f.agent.clone());
    assert!(service.reconcile_startup().await.is_empty());
    let after = evidence(&f).await;
    let rows = after["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap();
    assert!(rows
        .iter()
        .any(|r| r["status"] == "interrupted" && r["attemptNumber"] == 1));
    assert!(
        rows.iter().any(|r| r["mergePhase"] == "waiting_for_turn"
            && r["status"] == "pending"
            && r["requestedAt"] == requested
            && r["attemptNumber"] == 1),
        "recomposition must retain budget and queue: {after}"
    );
    assert_eq!(
        f.agent.deliveries.lock().unwrap().len(),
        2,
        "startup must not redeliver over the lost turn"
    );
    service.advance(&run.id).await.unwrap();
    assert_eq!(
        service
            .complete("agent-restart", true, None)
            .await
            .unwrap()
            .status,
        "succeeded"
    );
}

#[tokio::test]
async fn recompose_applied_integration_finishes_exactly_once() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use super::stage_pipeline_fixture::git;
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::stage_pipeline_step_attempt;
    use ticketry_workspace_runtime::{RunWorktreeIntegrationService, WorktreeStatusService};
    let f = Fixture::new().await;
    let child = f.child("applied", "module").await;
    let run = f
        .service
        .start(
            &f.decision("applied", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(child.join("applied.txt"), "applied").unwrap();
    git(&child, &["add", "."]);
    git(&child, &["commit", "-m", "applied"]);
    f.service
        .complete("agent-applied", true, None)
        .await
        .unwrap();
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema.execute("{ stagePipelineStepAttempts { nodes { id stepKind mergePhase baseTip integratedRange } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let before = serde_json::to_value(response.data).unwrap();
    let row = before["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mergePhase"] == "rebasing")
        .unwrap();
    // Apply the real external effect while its durable pipeline turn is still
    // held, then lose the composition before it can record step completion.
    let integration = RunWorktreeIntegrationService::new(WorktreeStatusService::new(f.db.clone()));
    let verified = integration
        .verify("tree-applied", row["baseTip"].as_str().unwrap())
        .await
        .unwrap();
    let landed = integration
        .integrate(row["id"].as_str().unwrap(), &verified)
        .await
        .unwrap();
    let tip = git(&f.repo, &["rev-parse", "main"]);
    let service = StagePipelineService::with_agent(f.db.clone(), f.agent.clone());
    assert!(service.reconcile_startup().await.is_empty());
    assert!(service.reconcile_startup().await.is_empty());
    assert_eq!(service.get(&run.id).await.unwrap().status, "succeeded");
    assert_eq!(f.agent.successes.lock().unwrap().as_slice(), &["applied"]);
    assert_eq!(git(&f.repo, &["rev-parse", "main"]), tip);
    let response = schema
        .execute("{ stagePipelineStepAttempts { nodes { mergePhase integratedRange } } }")
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let after = serde_json::to_value(response.data).unwrap();
    let integrated = after["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["mergePhase"] == "integrated")
        .collect::<Vec<_>>();
    assert_eq!(integrated.len(), 1);
    assert_eq!(integrated[0]["integratedRange"], landed.integrated_range);
}

#[tokio::test]
async fn recompose_acquired_turn_before_phase_save_releases_pending_holder() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::{merge_turn, stage_pipeline_step_attempt};
    let f = Fixture::new().await;
    let child = f.child("acquired", "module").await;
    let run = f
        .service
        .start(
            &f.decision("acquired", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    f.service
        .complete("agent-acquired", true, None)
        .await
        .unwrap();
    // Durable crash snapshot: acquisition committed, phase/base-tip save never
    // committed. This arrangement is observed through public generated reads.
    stage_pipeline_step_attempt::Entity::update_many()
        .col_expr(
            stage_pipeline_step_attempt::Column::Status,
            sea_orm::sea_query::Expr::value("pending"),
        )
        .col_expr(
            stage_pipeline_step_attempt::Column::MergePhase,
            sea_orm::sea_query::Expr::value("waiting_for_turn"),
        )
        .col_expr(
            stage_pipeline_step_attempt::Column::BaseTip,
            sea_orm::sea_query::Expr::value(None::<String>),
        )
        .filter(stage_pipeline_step_attempt::Column::PipelineRunId.eq(&run.id))
        .filter(stage_pipeline_step_attempt::Column::StepKind.eq("merge"))
        .exec(&f.db)
        .await
        .unwrap();
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    seaography::register_entity!(builder, merge_turn, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let query = "{ stagePipelineStepAttempts { nodes { status mergePhase attemptNumber requestedAt } } mergeTurns { nodes { status requestedAt } } }";
    let response = schema.execute(query).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let before = serde_json::to_value(response.data).unwrap();
    let requested = before["mergeTurns"]["nodes"][0]["requestedAt"].clone();
    assert_eq!(before["mergeTurns"]["nodes"][0]["status"], "holding");
    let service = StagePipelineService::with_agent(f.db.clone(), f.agent.clone());
    assert!(service.reconcile_startup().await.is_empty());
    let response = schema.execute(query).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let after = serde_json::to_value(response.data).unwrap();
    let turns = after["mergeTurns"]["nodes"].as_array().unwrap();
    assert!(
        turns.iter().all(|r| r["status"] != "holding"),
        "startup must release an acquired pending turn: {after}"
    );
    assert!(turns
        .iter()
        .any(|r| r["status"] == "waiting" && r["requestedAt"] == requested));
    let attempts = after["stagePipelineStepAttempts"]["nodes"]
        .as_array()
        .unwrap();
    assert!(attempts
        .iter()
        .any(|r| r["status"] == "interrupted" && r["attemptNumber"] == 1));
    assert!(attempts.iter().any(|r| r["status"] == "pending"
        && r["mergePhase"] == "waiting_for_turn"
        && r["requestedAt"] == requested
        && r["attemptNumber"] == 1));
}

#[tokio::test]
async fn pocock_public_pipeline_commands_preserve_retained_core_run() {
    use sea_orm::{EntityTrait, Set};
    use ticketry_entities::{stage_pipeline_run as run, stage_pipeline_step_attempt as attempt};
    if ticketry_edition::EDITION == ticketry_edition::Edition::Core {
        return;
    }
    let f = Fixture::new().await;
    let child = f.child("retained", "module").await;
    let decision = f.decision("retained", "module");
    run::Entity::insert(run::ActiveModel {
        id: Set("retained-pipeline".into()),
        decision_id: Set(decision.decision_id.clone()),
        issue_id: Set("retained".into()),
        issue_type_id: Set("type".into()),
        state_id: Set("implement".into()),
        workflow_revision: Set(1),
        agent_run_id: Set(Some("agent-retained".into())),
        worktree_id: Set(Some("tree-retained".into())),
        checkout_path: Set(child.to_string_lossy().into_owned()),
        launch_configuration: Set(serde_json::to_string(&decision).unwrap()),
        pipeline_snapshot: Set(serde_json::to_string(decision.pipeline.as_ref().unwrap()).unwrap()),
        status: Set("running".into()),
        current_step_index: Set(0),
        created_at: Set("2026-10-14T00:00:00Z".into()),
        updated_at: Set("2026-10-14T00:00:00Z".into()),
        ..Default::default()
    })
    .exec(&f.db)
    .await
    .unwrap();
    attempt::Entity::insert(attempt::ActiveModel {
        id: Set("retained-attempt".into()),
        pipeline_run_id: Set("retained-pipeline".into()),
        step_id: Set("build".into()),
        step_index: Set(0),
        attempt_number: Set(1),
        step_kind: Set("agent".into()),
        purpose: Set("primary".into()),
        status: Set("running".into()),
        agent_run_id: Set(Some("agent-retained".into())),
        created_at: Set("2026-10-14T00:00:00Z".into()),
        updated_at: Set("2026-10-14T00:00:00Z".into()),
        ..Default::default()
    })
    .exec(&f.db)
    .await
    .unwrap();
    let service = StagePipelineService::with_agent(f.db.clone(), f.agent.clone());
    let before = service.get("retained-pipeline").await.unwrap();
    assert_eq!(
        service.advance(&before.id).await.unwrap_err(),
        "edition_feature_unavailable"
    );
    assert_eq!(
        service
            .complete("agent-retained", false, Some("failure".into()))
            .await
            .unwrap_err(),
        "edition_feature_unavailable"
    );
    assert_eq!(service.get(&before.id).await.unwrap(), before);
    assert!(service.reconcile_startup().await.is_empty());
    assert!(service.reconcile().await.is_empty());
    assert_eq!(service.get(&before.id).await.unwrap(), before);
    assert!(child.is_dir());
    // Pocock refuses to start a new pipeline too; the core-gated pipeline
    // tests in this suite rely on that start.
    let fresh = f.child("fresh", "module").await;
    assert_eq!(
        service
            .start(
                &f.decision("fresh", "module"),
                fresh.to_string_lossy().into_owned(),
                None,
            )
            .await
            .unwrap_err(),
        "edition_feature_unavailable"
    );
}

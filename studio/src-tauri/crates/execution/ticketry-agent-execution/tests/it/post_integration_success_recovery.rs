//! Recover workflow completion independently of its integrated checkout.
#[path = "post_integration_success_fixture.rs"]
mod fixture;
use fixture::*;
use std::sync::Arc;
use ticketry_agent_execution::StagePipelineService;

#[tokio::test]
async fn repaired_success_edge_completes_integrated_result_after_checkout_cleanup() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let (f, id) = RecoveryFixture::new("").await;
    let before = f.evidence().await;
    let attempts = &before["stagePipelineStepAttempts"]["nodes"];
    assert!(attempts
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["stepKind"] == "merge"
            && a["status"] == "passed"
            && a["mergePhase"] == "integrated"
            && a["integratedRange"]
                .as_str()
                .is_some_and(|r| r.contains(".."))));
    let held = f.service.get(&id).await.unwrap();
    f.cleanup().await;
    f.repair_edge(true).await;
    // Restart the public service too: recovery cannot depend on process memory.
    let service = StagePipelineService::with_agent(
        f.db.clone(),
        Arc::new(WorkflowAgent {
            db: f.db.clone(),
            provider: f.provider.clone(),
        }),
    );
    let recovered = service
        .retry(&id)
        .await
        .expect("an integrated result can finish its state move after its checkout was swept");
    assert_eq!(recovered.id, id);
    assert_eq!(recovered.status, "succeeded");
    assert_eq!(recovered.pipeline_snapshot, held.pipeline_snapshot);
    assert_eq!(recovered.launch_configuration, held.launch_configuration);
    assert_eq!(
        f.provider.deliveries.lock().unwrap().len(),
        2,
        "recovery must not replay Agent or Merge"
    );
    let after = f.evidence().await;
    assert_eq!(
        &after["stagePipelineStepAttempts"]["nodes"], attempts,
        "the original passed attempts remain the evidence"
    );
    let item = ticketry_work_management::work_item(&f.db, TASK)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        item.state.as_deref(),
        Some("00000000-0000-0000-0000-000000002971")
    );
    assert_eq!(
        std::fs::read_to_string(f.repo.join("integrated.txt")).unwrap(),
        "finished work\n"
    );
}

#[tokio::test]
async fn pinned_success_target_survives_refusal_then_permission_repair_without_replaying_merge() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use sea_orm::EntityTrait;
    use ticketry_entities::issue_type;
    use ticketry_work_management::{update_transition, TransitionPatch};
    let (f, id) = RecoveryFixture::new(REVIEW).await;
    f.repair_edge(false).await;
    f.cleanup().await;
    let evidence = f.evidence().await;
    let still_held = f.service.retry(&id).await.unwrap();
    assert_eq!(still_held.id, id);
    assert_eq!(still_held.status, "held");
    assert_eq!(f.evidence().await, evidence);
    let revision = issue_type::Entity::find_by_id(TYPE)
        .one(&f.db)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    update_transition(
        &f.db,
        TransitionPatch {
            issue_type_id: TYPE.into(),
            from_state_id: IMPLEMENT.into(),
            to_state_id: REVIEW.into(),
            agent_allowed: Some(true),
            handoff: None,
            workflow_revision: revision,
        },
    )
    .await
    .unwrap();
    assert_eq!(f.service.retry(&id).await.unwrap().status, "succeeded");
    assert_eq!(f.evidence().await, evidence);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn legacy_success_hold_at_passed_merge_completes_after_cleanup() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use sea_orm::{ConnectionTrait, Statement};
    let (f, id) = RecoveryFixture::new("").await;
    let evidence = f.evidence().await;
    // Represent a durable pre-fix hold; the integrated attempt itself was
    // produced by the real service and Git, and is never fabricated.
    f.db.execute_raw(Statement::from_sql_and_values(
        f.db.get_database_backend(),
        "UPDATE stage_pipeline_runs SET current_step_index=1 WHERE id=?",
        [id.clone().into()],
    ))
    .await
    .unwrap();
    f.cleanup().await;
    f.repair_edge(true).await;
    let resumed = f.service.retry(&id).await.unwrap();
    assert_eq!(resumed.id, id);
    assert_eq!(resumed.status, "succeeded");
    assert_eq!(f.evidence().await, evidence);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn empty_success_target_refuses_ambiguous_edges_until_configuration_is_repaired() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use sea_orm::EntityTrait;
    use ticketry_entities::issue_type;
    use ticketry_work_management::{delete_transition, RevisionedTransition};
    let (f, id) = RecoveryFixture::new("").await;
    f.repair_edge(true).await;
    let other = f.alternate_edge().await;
    f.cleanup().await;
    let evidence = f.evidence().await;
    let refused = f.service.retry(&id).await.unwrap();
    assert_eq!(refused.status, "held");
    assert_eq!(refused.id, id);
    assert_eq!(f.evidence().await, evidence);
    let revision = issue_type::Entity::find_by_id(TYPE)
        .one(&f.db)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    delete_transition(
        &f.db,
        RevisionedTransition {
            issue_type_id: TYPE.into(),
            from_state_id: IMPLEMENT.into(),
            to_state_id: other.into(),
            workflow_revision: revision,
        },
    )
    .await
    .unwrap();
    assert_eq!(f.service.retry(&id).await.unwrap().status, "succeeded");
    assert_eq!(f.evidence().await, evidence);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn repaired_binding_selects_explicit_success_target_without_replaying_integrated_steps() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use sea_orm::EntityTrait;
    use ticketry_entities::issue_type;
    use ticketry_work_management::{
        patch_launch_binding, PatchLaunchBinding, PatchValue, StagePipelineDefinition,
        StagePipelineStep, StagePipelineStepKind,
    };
    let (f, id) = RecoveryFixture::new("").await;
    f.repair_edge(true).await;
    f.alternate_edge().await;
    f.cleanup().await;
    let evidence = f.evidence().await;
    let before = f.service.get(&id).await.unwrap();
    let revision = issue_type::Entity::find_by_id(TYPE)
        .one(&f.db)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    let authored = StagePipelineDefinition {
        version: 1,
        success_state_id: REVIEW.into(),
        steps: vec![StagePipelineStep {
            id: "00000000-0000-0000-0000-000000002973".into(),
            kind: StagePipelineStepKind::Agent,
            name: "Authored build".into(),
            prompt: Some("Build".into()),
            skills: vec![],
            command: None,
            timeout_seconds: None,
        }],
    };
    patch_launch_binding(
        &f.db,
        PatchLaunchBinding {
            issue_type_id: TYPE.into(),
            state_id: IMPLEMENT.into(),
            workflow_revision: revision,
            prompt: PatchValue::Value("Build".into()),
            required_skills: PatchValue::Value(vec![]),
            stage_skills: PatchValue::Value(vec![]),
            pipeline: PatchValue::Value(serde_json::to_value(authored).unwrap()),
            profile: PatchValue::Null,
            model_id: PatchValue::Value("00000000000000000000000000089371".into()),
            reasoning_id: PatchValue::Null,
            auto_start: PatchValue::Value(false),
            subtree_run_enabled: PatchValue::Value(false),
        },
    )
    .await
    .unwrap();
    let recovered = f.service.retry(&id).await.unwrap();
    assert_eq!(
        recovered.status, "succeeded",
        "a repaired explicit target resolves otherwise ambiguous outgoing edges"
    );
    assert_eq!(recovered.id, id);
    assert_eq!(
        recovered.pipeline_snapshot, before.pipeline_snapshot,
        "new authored steps must not replace completed launch evidence"
    );
    assert_eq!(recovered.launch_configuration, before.launch_configuration);
    assert_eq!(f.evidence().await, evidence);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), 2);
    let item = ticketry_work_management::work_item(&f.db, TASK)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        item.state.as_deref(),
        Some("00000000-0000-0000-0000-000000002971")
    );
}

#[tokio::test]
async fn repaired_success_edge_finishes_with_retained_checkout_without_redelivering_merge() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let (f, id) = RecoveryFixture::new("").await;
    let evidence = f.evidence().await;
    let tip = super::stage_pipeline_fixture::git(&f.repo, &["rev-parse", "main"]);
    f.repair_edge(true).await;
    let recovered = f.service.retry(&id).await.unwrap();
    assert_eq!(recovered.status, "succeeded");
    assert_eq!(recovered.id, id);
    assert!(f.checkout.exists());
    assert_eq!(
        super::stage_pipeline_fixture::git(&f.repo, &["rev-parse", "main"]),
        tip
    );
    assert_eq!(f.evidence().await, evidence);
    assert_eq!(f.provider.deliveries.lock().unwrap().len(), 2);
}

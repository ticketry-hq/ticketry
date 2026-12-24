//! Explicit Merge retry and independent Run item delivery in a retained checkout.
use std::sync::Arc;

use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use ticketry_agent_execution::{
    execute_launch_delivery, launch_run_item, RunItemRequest, StagePipelineService,
};
use ticketry_entities::{
    agent_run, issue_type, launch_material, stage_pipeline_run, stage_pipeline_step_attempt,
    worktree,
};
use ticketry_runs::RunHostKind;
use ticketry_terminal::{CleanupCause, TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    patch_launch_binding, LaunchPolicyDecision, PatchLaunchBinding, PatchValue,
};

use super::post_integration_handoff::{child, database, ProviderBoundary};
use super::stage_pipeline_fixture::{Agent, Fixture};

const TASK: &str = "00000000000000000000000000089307";
const TYPE: &str = "00000000000000000000000000089304";
const STATE: &str = "00000000000000000000000000089302";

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
async fn run_item_adds_beside_active_and_held_pipeline_in_the_retained_run_worktree() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let repo = Fixture::new().await;
    let db = database(repo._root.path(), &repo.repo).await;
    let path = child(&db, &repo.repo, repo._root.path(), TASK).await;
    let revision = issue_type::Entity::find_by_id(TYPE)
        .one(&db)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    patch_launch_binding(
        &db,
        PatchLaunchBinding {
            issue_type_id: TYPE.into(),
            state_id: STATE.into(),
            workflow_revision: revision,
            prompt: PatchValue::Value("Implement this ticket.".into()),
            required_skills: PatchValue::Unset,
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Null,
            model_id: PatchValue::Value("00000000000000000000000000089371".into()),
            reasoning_id: PatchValue::Null,
            auto_start: PatchValue::Value(false),
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap();

    let runtime = Arc::new(ProviderBoundary::default());
    let launch = TerminalLaunchService::new(db.clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(db.clone(), runtime.clone());
    let run_item = || {
        launch_run_item(
            &db,
            &launch,
            &cleanup,
            RunItemRequest {
                issue_id: TASK.into(),
                host: Some(RunHostKind::Terminal),
                ..Default::default()
            },
        )
    };
    let kickoff = run_item().await.unwrap();
    let running = stage_pipeline_run::Entity::find()
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(running.status, "running");
    assert_eq!(
        running.agent_run_id.as_deref(),
        Some(kickoff.agent_run_id.as_str())
    );
    assert_eq!(running.checkout_path, path.to_str().unwrap());
    let decision: LaunchPolicyDecision =
        serde_json::from_str(&running.launch_configuration).unwrap();
    let kickoff_run = agent_run::Entity::find_by_id(&kickoff.agent_run_id)
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    assert!(kickoff_run.workflow_chat);
    let material = launch_material::Entity::find()
        .filter(launch_material::Column::AgentRunId.eq(&kickoff.agent_run_id))
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(material.request_id, decision.idempotency_key);
    let replay = execute_launch_delivery(&db, &launch, &cleanup, &decision)
        .await
        .unwrap();
    assert_eq!(replay.agent_run_id, kickoff.agent_run_id);
    assert_eq!(runtime.0.lock().unwrap().len(), 1);

    let service = StagePipelineService::with_agent(db.clone(), Arc::new(Agent::default()));
    let added_while_running = run_item().await.unwrap();
    assert_eq!(service.get(&running.id).await.unwrap(), running);
    let mut merge = service
        .complete(&kickoff.agent_run_id, true, None)
        .await
        .unwrap();
    assert_eq!(merge.current_step_index, 1);
    for _ in 0..3 {
        merge = service
            .complete(
                merge.agent_run_id.as_deref().unwrap(),
                false,
                Some("failed".into()),
            )
            .await
            .unwrap();
    }
    let held = service.get(&running.id).await.unwrap();
    assert_eq!(held.status, "held");
    cleanup
        .cleanup(
            &kickoff.agent_run_id,
            CleanupCause::Explicit,
            "ended-kickoff",
        )
        .await
        .unwrap();
    assert!(!ticketry_runs::has_live_workflow_run(&db, TASK)
        .await
        .unwrap());

    let attempts = || {
        stage_pipeline_step_attempt::Entity::find()
            .filter(stage_pipeline_step_attempt::Column::PipelineRunId.eq(&held.id))
            .order_by_asc(stage_pipeline_step_attempt::Column::Id)
            .all(&db)
    };
    let before = attempts().await.unwrap();
    let worktree_id = held.worktree_id.as_ref().unwrap();
    let checkout = || worktree::Entity::find_by_id(worktree_id).one(&db);
    let owned = checkout().await.unwrap().unwrap();
    let added_while_held = run_item().await.unwrap();
    assert_ne!(
        added_while_running.agent_run_id,
        added_while_held.agent_run_id
    );
    for added in [added_while_running, added_while_held] {
        let run = agent_run::Entity::find_by_id(&added.agent_run_id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert!(!run.workflow_chat);
        assert!(run.ended_at.is_none());
        assert_eq!(run.cwd.as_deref(), path.to_str());
        assert!(!run
            .initial_prompt
            .as_deref()
            .unwrap()
            .contains("complete_pipeline_step"));
    }
    assert_eq!(
        stage_pipeline_run::Entity::find().all(&db).await.unwrap(),
        [held.clone()]
    );
    assert_eq!(attempts().await.unwrap(), before);
    assert_eq!(checkout().await.unwrap().unwrap(), owned);
    assert_eq!(runtime.0.lock().unwrap().len(), 3);

    let retried = service.retry(&held.id).await.unwrap();
    assert_ne!(retried.id, held.id);
    assert_eq!(retried.worktree_id, held.worktree_id);
    assert_eq!(retried.checkout_path, held.checkout_path);
    assert_eq!(retried.current_step_index, held.current_step_index);
    assert_eq!(service.get(&held.id).await.unwrap().status, "cancelled");
    assert_eq!(attempts().await.unwrap(), before);
}

//! A durable close cannot be missed when a ticket reopens between sweeps.

use sea_orm::EntityTrait;
use ticketry_agent_execution::ExecutionReconciliationService;
use ticketry_entities::{issue, issue_type};
use ticketry_work_management::{
    create_state, create_transition, transition, CallerScope, CreateState, LaunchPolicyResolver,
    NewTransition, TransitionOrigin, TransitionWorkItem,
};

use super::{ready_slot, ChatDelivery, CLAIMED_CHILD};

#[tokio::test]
async fn close_then_reopen_ends_the_old_chats_and_preserves_a_chat_started_after_reopening() {
    let chat = ChatDelivery::with(ready_slot()).await;
    ticketry_workspace_runtime::install_workspace_operations(&chat.database)
        .await
        .unwrap();
    ticketry_agent_execution::install_stage_pipeline_schema(&chat.database)
        .await
        .unwrap();
    ticketry_work_management::install_workflow_handoff_schema(&chat.database)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_stage_skills_schema(&chat.database)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_profile_schema(&chat.database)
        .await
        .unwrap();
    let old_workflow = chat
        .record_user_start("before-close-workflow", CallerScope::Interactive)
        .await;
    let old_workflow = chat.deliver(&old_workflow).await.unwrap();
    let old_added = chat
        .record_user_start("before-close-added", CallerScope::Interactive)
        .await;
    let old_added = chat.deliver(&old_added).await.unwrap();
    let item = issue::Entity::find_by_id(CLAIMED_CHILD)
        .one(&chat.database)
        .await
        .unwrap()
        .unwrap();
    let open = item.state_id.clone().unwrap();
    let closed = create_state(
        &chat.database,
        CreateState {
            project_id: item.project_id,
            name: "Closed between sweeps".into(),
            group: "completed".into(),
            color: None,
        },
        None,
    )
    .await
    .unwrap();
    for (from, to) in [(&open, &closed), (&closed, &open)] {
        let kind = issue_type::Entity::find_by_id(&item.issue_type_id)
            .one(&chat.database)
            .await
            .unwrap()
            .unwrap();
        create_transition(
            &chat.database,
            NewTransition {
                issue_type_id: kind.id,
                from_state_id: from.clone(),
                to_state_id: to.clone(),
                agent_allowed: true,
                handoff: false,
                workflow_revision: kind.workflow_revision,
            },
        )
        .await
        .unwrap();
    }
    for target in [&closed, &open] {
        transition(
            &chat.database,
            TransitionWorkItem {
                id: CLAIMED_CHILD.into(),
                target_state_id: target.clone(),
                origin: TransitionOrigin::Human,
            },
            None,
        )
        .await
        .unwrap();
    }
    // No sweep or sleep separates the two real transitions and this start.
    let newer = chat
        .record_user_start("after-reopen", CallerScope::Interactive)
        .await;
    let newer = chat.deliver(&newer).await.unwrap();
    let reconcile = ExecutionReconciliationService::with_cleanup(
        chat.database.clone(),
        LaunchPolicyResolver::new(chat.database.clone()),
        chat.launch.clone(),
        chat.cleanup.clone(),
    );
    let report = Box::pin(reconcile.reconcile_automation(10)).await;
    assert!(
        report.automation_failures.is_empty(),
        "{:?}",
        report.automation_failures
    );
    assert!(chat.ended(&old_workflow.agent_run_id).await);
    assert!(chat.ended(&old_added.agent_run_id).await);
    assert!(!chat.ended(&newer.agent_run_id).await);
}

//! Workflow and Added chats on one ticket (ADR 0016): person starts share the
//! checkout, replacement ends only the Workflow chat, and a closed ticket ends
//! every chat.

use sea_orm::ConnectionTrait;
use ticketry_work_management::{record, LaunchPolicyDecision};

use super::{decision, ready_slot, ChatDelivery, CLAIMED_CHILD};

#[tokio::test]
async fn user_starts_share_the_checkout_and_replacement_only_ends_the_workflow_chat() {
    use ticketry_work_management::CallerScope;
    let chat = ChatDelivery::with(ready_slot()).await;
    let first = chat
        .record_user_start("workflow-chat", CallerScope::Interactive)
        .await;
    let first = chat.deliver(&first).await.unwrap();
    let second = chat
        .record_user_start("added-chat", CallerScope::RunNow)
        .await;
    let second = chat.deliver(&second).await.unwrap();

    assert!(chat.workflow_role(&first.agent_run_id).await);
    assert!(!chat.workflow_role(&second.agent_run_id).await);
    let starts = chat.host.started();
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0].worktree_path, starts[1].worktree_path);
    assert_eq!(
        starts[0].ticket.as_ref().unwrap().branch,
        starts[1].ticket.as_ref().unwrap().branch
    );
    assert!(chat.host.ended().is_empty());

    let replacement = chat
        .record_user_start("replacement-chat", CallerScope::Subtree)
        .await;
    let replacement = chat.deliver(&replacement).await.unwrap();
    assert!(chat.workflow_role(&replacement.agent_run_id).await);
    assert!(chat.ended(&first.agent_run_id).await);
    assert!(!chat.ended(&second.agent_run_id).await);
    assert_eq!(chat.host.ended(), [first.agent_run_id]);

    ticketry_runs::end_chat_run(
        &chat.database,
        &replacement.agent_run_id,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    assert!(!chat.ended(&second.agent_run_id).await);
    assert!(!chat.workflow_role(&second.agent_run_id).await);
}

#[tokio::test]
async fn closing_a_ticket_ends_both_workflow_and_added_chats() {
    use ticketry_agent_execution::ExecutionReconciliationService;
    use ticketry_work_management::{CallerScope, LaunchPolicyResolver};

    let chat = ChatDelivery::with(ready_slot()).await;
    ticketry_workspace_runtime::install_workspace_operations(&chat.database)
        .await
        .unwrap();
    let first = chat
        .record_user_start("closed-workflow", CallerScope::Interactive)
        .await;
    let first = chat.deliver(&first).await.unwrap();
    let second = chat
        .record_user_start("closed-added", CallerScope::Interactive)
        .await;
    let second = chat.deliver(&second).await.unwrap();
    let terminal = record(
        &chat.database,
        &LaunchPolicyDecision {
            chat_environment_id: None,
            decision_id: "closed-terminal".to_owned(),
            idempotency_key: "closed-terminal".to_owned(),
            caller_scope: CallerScope::Interactive,
            host: Some("terminal".to_owned()),
            ..decision()
        },
    )
    .await
    .unwrap();
    let terminal = chat.deliver(&terminal).await.unwrap();
    ticketry_agent_execution::install_stage_pipeline_schema(&chat.database)
        .await
        .unwrap();
    chat.database
        .execute_unprepared(&format!(
            "UPDATE worktracker_state SET \"group\" = 'cancelled'
         WHERE id = (SELECT state_id FROM worktracker_issue WHERE id = '{CLAIMED_CHILD}');"
        ))
        .await
        .unwrap();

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
    assert!(chat.ended(&first.agent_run_id).await);
    assert!(chat.ended(&second.agent_run_id).await);
    assert!(chat.ended(&terminal.agent_run_id).await);
}

/// Two people start a run on one ticket at the same moment, one in a chat and
/// one in a terminal. The launch preparation transaction serializes them:
/// neither is refused, and exactly one becomes the Workflow chat.
#[tokio::test]
async fn simultaneous_person_starts_both_run_and_exactly_one_is_the_workflow_chat() {
    use std::sync::Arc;
    use ticketry_work_management::CallerScope;

    let chat = Arc::new(ChatDelivery::with(ready_slot()).await);
    let in_chat = chat
        .record_user_start("simultaneous-chat", CallerScope::Interactive)
        .await;
    let in_terminal = record(
        &chat.database,
        &LaunchPolicyDecision {
            chat_environment_id: None,
            decision_id: "simultaneous-terminal".to_owned(),
            idempotency_key: "request-simultaneous-terminal".to_owned(),
            caller_scope: CallerScope::RunNow,
            host: Some("terminal".to_owned()),
            ..decision()
        },
    )
    .await
    .unwrap();

    let starts = [in_chat, in_terminal].map(|decision| {
        let chat = chat.clone();
        tokio::spawn(async move { chat.deliver(&decision).await })
    });
    let mut launched = Vec::new();
    for start in starts {
        launched.push(start.await.unwrap().expect("neither start is refused"));
    }

    let mut workflow = 0;
    for run in &launched {
        assert!(!chat.ended(&run.agent_run_id).await, "both runs stay live");
        workflow += usize::from(chat.workflow_role(&run.agent_run_id).await);
    }
    assert_eq!(workflow, 1, "exactly one start takes the Workflow role");
    assert_eq!(chat.host.started().len(), 1);
    assert!(chat.host.ended().is_empty());
}

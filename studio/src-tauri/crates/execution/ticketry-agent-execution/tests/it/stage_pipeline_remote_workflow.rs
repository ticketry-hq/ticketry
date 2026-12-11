//! A Stage Pipeline's success move whose Workflow chat lives on another Mac
//! (CDN-3699). Like an authored move, it asks that Mac to end or continue the
//! chat through the shared Board Workflow sender instead of being refused.
#[allow(dead_code)]
#[path = "post_integration_success_fixture.rs"]
mod fixture;
use fixture::*;
use sea_orm::{ConnectionTrait, DbBackend, EntityTrait, Statement};
use std::sync::{Arc, Mutex};
use ticketry_agent_execution::StagePipelineService;
use ticketry_entities::issue_type;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    patch_launch_binding, BoardWorkflowAction, BoardWorkflowOutcome, BoardWorkflowRequest,
    BoardWorkflowSlot, PatchLaunchBinding, PatchValue,
};

const OWNER_MAC: &str = "travel-mac";
const WORKFLOW_RUN: &str = "remote-workflow-chat";

#[tokio::test]
async fn pipeline_success_asks_the_owning_mac_to_end_its_workflow_chat() {
    success_reaches_remote_workflow_chat(BoardWorkflowAction::End).await;
}

#[tokio::test]
async fn pipeline_success_hands_off_to_the_workflow_chat_on_another_mac() {
    success_reaches_remote_workflow_chat(BoardWorkflowAction::Continue).await;
}

async fn success_reaches_remote_workflow_chat(action: BoardWorkflowAction) {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let handoff = action == BoardWorkflowAction::Continue;
    let (f, id) = RecoveryFixture::new("").await;
    board_with_remote_workflow_chat(&f).await;
    f.repair_edge_with(true, handoff).await;
    auto_start_review(&f).await;

    let runtime = Arc::new(super::post_integration_handoff::ProviderBoundary::default());
    let slot = BoardWorkflowSlot::default();
    let production = |slot: &BoardWorkflowSlot| {
        StagePipelineService::production(
            f.db.clone(),
            TerminalLaunchService::new(f.db.clone(), runtime.clone())
                .with_board_workflow(slot.clone()),
            TerminalCleanupService::new(f.db.clone(), runtime.clone()),
        )
    };

    // Without a Board transport the move is refused and names the owning Mac.
    let refused = production(&slot).retry(&id).await.unwrap();
    assert_eq!(refused.status, "held");
    let reason = refused.held_reason.unwrap_or_default();
    assert!(
        reason.starts_with("success_transition_refused:") && reason.contains("Travel Mac"),
        "{reason}"
    );
    assert_eq!(state_of_task(&f).await, IMPLEMENT);

    // A failed peer request holds the final move and preserves its identity.
    let requests = Arc::new(Mutex::new(Vec::<(String, BoardWorkflowRequest)>::new()));
    let seen = requests.clone();
    slot.install(move |mac, request| {
        let outcome = match request.action {
            BoardWorkflowAction::End => BoardWorkflowOutcome::Ended,
            BoardWorkflowAction::Continue => BoardWorkflowOutcome::Continued,
        };
        let mut seen = seen.lock().unwrap();
        let first = seen.is_empty();
        seen.push((mac, request));
        async move {
            if first {
                return Err(match action {
                    BoardWorkflowAction::End => "workflow_peer_unavailable",
                    BoardWorkflowAction::Continue => "workflow_peer_refused",
                });
            }
            Ok(outcome)
        }
    });
    let service = production(&slot);
    let waiting = service.retry(&id).await.unwrap();
    assert_eq!(waiting.status, "held");
    assert!(waiting.held_reason.unwrap().contains("Travel Mac"));
    assert_eq!(state_of_task(&f).await, IMPLEMENT);
    assert_eq!(service.advance(&id).await.unwrap().status, "held");
    assert_eq!(requests.lock().unwrap().len(), 1);

    let recovered = service.retry(&id).await.unwrap();
    assert_eq!(recovered.id, id);
    assert_eq!(recovered.status, "succeeded", "{:?}", recovered.held_reason);
    assert_eq!(state_of_task(&f).await, REVIEW);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "one request per explicit attempt");
    assert_eq!(requests[0], requests[1], "Retry replays the exact pinned request");
    let (mac, request) = &requests[0];
    assert_eq!(mac, OWNER_MAC);
    assert_eq!(request.run_id, WORKFLOW_RUN);
    assert_eq!(request.action, action);
    assert_eq!(request.issue_id, TASK);
    assert_eq!(request.from_state_id, IMPLEMENT);
    assert_eq!(request.destination_state_id, REVIEW);
    assert!(
        runtime.0.lock().unwrap().is_empty(),
        "the success move launches nothing itself"
    );
}

/// Make this database a Board Mac that sees a live Workflow chat for the
/// ticket on another Mac, as board sync replicates it.
async fn board_with_remote_workflow_chat(f: &RecoveryFixture) {
    ticketry_settings::install_board_people_schema(&f.db)
        .await
        .unwrap();
    ticketry_board_sync::initialize_clock(&f.db, "office-mac")
        .await
        .unwrap();
    ticketry_settings::assign_board_person(
        &f.db,
        "Office Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    ticketry_runs::install_board_run_presence(&f.db).await.unwrap();
    ticketry_work_management::install_board_workflow_journal(&f.db)
        .await
        .unwrap();
    ticketry_work_management::install_board_workflow_end_receipts(&f.db)
        .await
        .unwrap();
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_run_presence (board_mac_id, run_id, issue_id, host, agent,
             workflow_chat, started_at, updated_at, state, mac_name)
         VALUES (?, ?, ?, 't3_thread', 'codex', 1, '2026-12-11T09:00:00Z',
             '2026-12-11T09:00:00Z', 'running', 'Travel Mac')",
        [OWNER_MAC.into(), WORKFLOW_RUN.into(), TASK.into()],
    ))
    .await
    .unwrap();
}

async fn auto_start_review(f: &RecoveryFixture) {
    let revision = issue_type::Entity::find_by_id(TYPE)
        .one(&f.db)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    patch_launch_binding(
        &f.db,
        PatchLaunchBinding {
            issue_type_id: TYPE.into(),
            state_id: REVIEW.into(),
            workflow_revision: revision,
            prompt: PatchValue::Value("Review this ticket.".into()),
            required_skills: PatchValue::Unset,
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Null,
            // The fixture's unattended-capable model, as post_integration_workflow uses.
            model_id: PatchValue::Value("00000000000000000000000000089371".into()),
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Value(true),
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap();
}

async fn state_of_task(f: &RecoveryFixture) -> String {
    ticketry_entities::issue::Entity::find_by_id(TASK)
        .one(&f.db)
        .await
        .unwrap()
        .unwrap()
        .state_id
        .unwrap()
}

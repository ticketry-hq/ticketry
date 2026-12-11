//! CDN-3688: a closed state reached while a Mac is away ends that Mac's own
//! live runs once it catches up (spec "Closed states (H11)").

use super::*;
use sea_orm::EntityTrait;
use ticketry_entities::agent_run;
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices};

const CHAT_RUN: &str = "6d0c9a1f42e34f1c9a3b5e7d2c1f0a88";

#[tokio::test]
async fn a_close_made_while_apart_ends_the_away_macs_runs_after_catch_up() {
    let board = MoveBoard::start().await;
    let closed = state(&board.left, &board.project, "Board closed", "completed").await;
    field(
        &board.left,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:false,workflow_revision:$r){id}}",
        json!({"t":board.kind,"a":board.queue,"b":closed,"r":revision(&board.left, &board.kind).await}),
        "create_issue_type_transition",
    ).await;
    // A person can start a run on the ticket where it waits.
    field(
        &board.left,
        r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Work on this ticket.",auto_start:false){autoStart}}"#,
        json!({"t":board.kind,"s":board.queue,"r":revision(&board.left, &board.kind).await}),
        "upsert_issue_type_launch_binding",
    ).await;
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;

    // The right Mac owns two live runs: a terminal started by a person and a
    // chat. The left Mac learns of them, then the link goes down.
    let runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let launch = TerminalLaunchService::new(board.right.database().clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(board.right.database().clone(), runtime.clone());
    let terminal = ticketry_agent_execution::launch_run_item(
        board.right.database(),
        &launch,
        &cleanup,
        board.id.as_str().unwrap().into(),
        Some(RunHostKind::Terminal),
        None,
    )
    .await
    .unwrap()
    .agent_run_id;
    runtime.set(
        &terminal,
        [ticketry_terminal::CleanupRuntimeObservation::Running],
    );
    prepare_chat_run(&board).await;
    sync(&board.left, &board.right, &mut link).await;
    for run in [terminal.as_str(), CHAT_RUN] {
        assert!(!ended(&board.right, run).await, "{run} starts live");
    }

    // Apart: the left Mac closes the ticket. Its own reconciliation has
    // nothing to end, and the right Mac's runs stay live until it hears.
    board.move_on(&board.left, &closed).await;
    let left_runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let report = Box::pin(reconciler(&board.left, &left_runtime).reconcile_automation(16)).await;
    assert!(
        report.automation_failures.is_empty(),
        "{:?}",
        report.automation_failures
    );
    assert!(left_runtime.events().is_empty());
    let right = reconciler(&board.right, &runtime);
    let report = Box::pin(right.reconcile_automation(16)).await;
    assert!(
        report.automation_failures.is_empty(),
        "{:?}",
        report.automation_failures
    );
    for run in [terminal.as_str(), CHAT_RUN] {
        assert!(
            !ended(&board.right, run).await,
            "{run} ended before catch-up"
        );
    }

    sync(&board.left, &board.right, &mut link).await;
    assert_eq!(board.current_state(&board.right).await, closed);
    let report = Box::pin(right.reconcile_automation(16)).await;
    assert!(
        report.automation_failures.is_empty(),
        "{:?}",
        report.automation_failures
    );
    for run in [terminal.as_str(), CHAT_RUN] {
        assert!(
            ended(&board.right, run).await,
            "{run} still live after catch-up"
        );
    }
    assert_eq!(runtime.events().last(), Some(&format!("kill:{terminal}")));
    assert!(left_runtime.events().is_empty());
}

async fn prepare_chat_run(board: &MoveBoard) {
    let ticket = board.id.as_str().unwrap().replace('-', "");
    RunsServices::new(board.right.database().clone())
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: CHAT_RUN.into(),
                agent_run_id: CHAT_RUN.into(),
                automation_attempt_id: None,
                request_id: CHAT_RUN.into(),
                project_id: board.project.clone(),
                issue_id: ticket.clone(),
                scope: "task".into(),
                provider: Some("codex".into()),
                target_kind: "task".into(),
                target_id: ticket,
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot::default(),
        })
        .await
        .unwrap();
}

async fn ended(board: &BoardBackend, run: &str) -> bool {
    agent_run::Entity::find_by_id(run)
        .one(board.database())
        .await
        .unwrap()
        .unwrap()
        .ended_at
        .is_some()
}

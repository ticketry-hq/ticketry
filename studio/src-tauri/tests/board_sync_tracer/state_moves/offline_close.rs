//! CDN-3688: a closed state reached while a Mac is away ends that Mac's own
//! live runs once it catches up (spec "Closed states (H11)").

use super::*;
use sea_orm::EntityTrait;
use ticketry_agent_execution::ExecutionReconciliationService;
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
        ticketry_agent_execution::RunItemRequest {
            issue_id: board.id.as_str().unwrap().into(),
            host: Some(RunHostKind::Terminal),
            ..Default::default()
        },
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

/// The away Mac never sees the ticket closed: by the time it catches up the
/// ticket is open again and the destination is no longer a closed state.
/// The received close still ends Workflow and Added runs. A run started
/// after catch-up is untouched, including on repeated passes and re-syncs.
#[tokio::test]
async fn an_offline_close_then_reopen_still_ends_runs_after_reclassification() {
    let board = MoveBoard::start().await;
    let closed = state(&board.left, &board.project, "Board closed", "completed").await;
    prepare_round_trip(&board, &closed).await;
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;

    let runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let terminal = start_terminal(&board, &runtime).await;
    prepare_chat_run(&board).await;
    let mut roles = vec![
        workflow_chat(&board.right, &terminal).await,
        workflow_chat(&board.right, CHAT_RUN).await,
    ];
    roles.sort();
    assert_eq!(roles, [false, true], "one Workflow chat and one Added chat");
    sync(&board.left, &board.right, &mut link).await;

    // Apart: the author closes and reopens the ticket, then changes the state.
    board.move_on(&board.left, &closed).await;
    board.move_on(&board.left, &board.queue).await;
    reclassify(&board.left, &closed, "started").await;
    let right = reconciler(&board.right, &runtime);
    reconcile(&right).await;
    for run in [terminal.as_str(), CHAT_RUN] {
        assert!(
            !ended(&board.right, run).await,
            "{run} ended before catch-up"
        );
    }

    sync(&board.left, &board.right, &mut link).await;
    assert_eq!(board.current_state(&board.right).await, board.queue);
    assert_eq!(state_group(&board.right, &closed).await, "started");
    // A person starts a run after catch-up, before the next pass.
    let after = start_terminal(&board, &runtime).await;
    reconcile(&right).await;
    for run in [terminal.as_str(), CHAT_RUN] {
        assert!(
            ended(&board.right, run).await,
            "{run} still live after catch-up"
        );
    }
    assert!(
        !ended(&board.right, &after).await,
        "a start after catch-up ended"
    );

    // Idempotent: more passes and a re-sync end nothing more.
    reconcile(&right).await;
    sync(&board.left, &board.right, &mut link).await;
    reconcile(&right).await;
    assert!(
        !ended(&board.right, &after).await,
        "a later pass ended a new run"
    );
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|event| event.starts_with("kill:"))
            .collect::<Vec<_>>(),
        [&format!("kill:{terminal}")]
    );
}

#[tokio::test]
async fn an_offline_open_move_does_not_end_runs_when_its_destination_becomes_closed() {
    let board = MoveBoard::start().await;
    let open = state(&board.left, &board.project, "Board open", "started").await;
    prepare_round_trip(&board, &open).await;
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;

    prepare_chat_run(&board).await;
    sync(&board.left, &board.right, &mut link).await;

    // The receiving Mac already considers the destination closed when the
    // authored open move arrives. Receipt-time lookup would misread it.
    board.move_on(&board.left, &open).await;
    board.move_on(&board.left, &board.queue).await;
    reclassify(&board.right, &open, "cancelled").await;
    sync(&board.left, &board.right, &mut link).await;
    assert_eq!(board.current_state(&board.right).await, board.queue);
    assert_eq!(state_group(&board.right, &open).await, "cancelled");

    let runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    reconcile(&reconciler(&board.right, &runtime)).await;
    assert!(
        !ended(&board.right, CHAT_RUN).await,
        "an authored open move ended a run"
    );
}

async fn prepare_round_trip(board: &MoveBoard, destination: &Value) {
    for (from, to) in [(&board.queue, destination), (destination, &board.queue)] {
        field(
            &board.left,
            "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:false,workflow_revision:$r){id}}",
            json!({"t":board.kind,"a":from,"b":to,"r":revision(&board.left, &board.kind).await}),
            "create_issue_type_transition",
        ).await;
    }
    field(
        &board.left,
        r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Work on this ticket.",auto_start:false){autoStart}}"#,
        json!({"t":board.kind,"s":board.queue,"r":revision(&board.left, &board.kind).await}),
        "upsert_issue_type_launch_binding",
    ).await;
}

async fn reclassify(board: &BoardBackend, id: &Value, group: &str) {
    let updated = field(
        board,
        "mutation($id:String!,$g:String!){update_state(id:$id,group:$g){group}}",
        json!({"id":id,"g":group}),
        "update_state",
    )
    .await;
    assert_eq!(updated["group"], group);
}

async fn state_group(board: &BoardBackend, id: &Value) -> Value {
    field(
        board,
        "query($id:String!){worktrackerState(filters:{id:{eq:$id}}){nodes{group}}}",
        json!({"id":id}),
        "worktrackerState",
    )
    .await["nodes"][0]["group"]
        .clone()
}

async fn start_terminal(
    board: &MoveBoard,
    runtime: &Arc<terminal_runtime::ScriptedRuntime>,
) -> String {
    let launch = TerminalLaunchService::new(board.right.database().clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(board.right.database().clone(), runtime.clone());
    let run = ticketry_agent_execution::launch_run_item(
        board.right.database(),
        &launch,
        &cleanup,
        ticketry_agent_execution::RunItemRequest {
            issue_id: board.id.as_str().unwrap().into(),
            host: Some(RunHostKind::Terminal),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .agent_run_id;
    runtime.set(
        &run,
        [ticketry_terminal::CleanupRuntimeObservation::Running],
    );
    run
}

async fn reconcile(service: &ExecutionReconciliationService) {
    let report = Box::pin(service.reconcile_automation(16)).await;
    assert!(
        report.automation_failures.is_empty(),
        "{:?}",
        report.automation_failures
    );
}

async fn workflow_chat(board: &BoardBackend, run: &str) -> bool {
    agent_run::Entity::find_by_id(run)
        .one(board.database())
        .await
        .unwrap()
        .unwrap()
        .workflow_chat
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

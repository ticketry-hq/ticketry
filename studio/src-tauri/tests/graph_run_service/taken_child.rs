//! A launch that starts mid-press on a selected child (ADR 0016). Interactive
//! launches take no Graph Run lock. A person's run that takes the child's
//! Workflow chat role takes the child, so the press skips it. A task shell
//! holds no Workflow role, so the press still launches the child beside it.
use super::*;
use ticketry_launch::{CreateTerminalSession, TerminalLaunchKind};

struct MidPress {
    // Keeps the database and disposable profile alive for the assertions.
    _harness: TerminalLifecycleHarness,
    database: DatabaseConnection,
    launched: Vec<String>,
    interactive_run: String,
}

/// Press the parallel campaign and start `interactive` on READY once the
/// press is spawning its first child.
async fn press_while_launching(interactive: CreateTerminalSession) -> MidPress {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    let runtime = Arc::new(SlowRuntime::default());
    let terminal = launch_service(database.clone(), runtime.clone());
    let press_service = service_with_terminal(&database, terminal.clone());

    let press = press_service.create_or_press(GraphRunRequest {
        root_id: TASK_ID.to_owned(),
        access: GraphAccess::project(PROJECT_ID),
        mode: Some(ExecutionMode::Parallel),
        provider_override: None,
    });
    let mid_press = async {
        runtime.first_start.notified().await;
        terminal.create(interactive).await
    };
    let (pressed, started) = tokio::join!(press, mid_press);

    let started = started.expect("the interactive launch starts");
    let pressed = pressed.expect("the press completes");
    let mut launched = task_ids(&pressed)
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    launched.sort_unstable();
    MidPress {
        _harness: harness,
        database,
        launched,
        interactive_run: started.agent_run_id,
    }
}

async fn workflow_chat(database: &DatabaseConnection, run_id: &str) -> i64 {
    scalar(
        database,
        &format!("SELECT workflow_chat FROM agent_runs WHERE id='{run_id}'"),
    )
    .await
}

/// A person's Run item on a child with no Workflow chat takes that role, so
/// the press skips the child and still launches every other one.
#[tokio::test]
async fn parallel_press_skips_a_child_another_launch_took_mid_press() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return; // Pocock refuses parallel presses; see the Pocock mode test.
    }
    let mut run_item = task_shell_request(READY);
    run_item.client_request_id = format!("run-item-{READY}");
    run_item.kind = TerminalLaunchKind::Task;
    run_item.provider = Some("codex".to_owned());
    run_item.prompt = Some("Run item".to_owned());
    let press = press_while_launching(run_item).await;
    let database = &press.database;

    assert_eq!(press.launched, [CHILD_A, CHILD_B, BLOCKED]);
    assert_eq!(
        workflow_chat(database, &press.interactive_run).await,
        1,
        "the person's run took the child's Workflow chat role"
    );
    assert_eq!(
        scalar(
            database,
            &format!("SELECT COUNT(*) FROM worktrees WHERE task_id='{READY}' AND ephemeral=1")
        )
        .await,
        0,
        "the child taken by an interactive launch must not receive a campaign checkout"
    );
    // The only run on the taken child is the person's own.
    assert_eq!(
        scalar(
            database,
            &format!(
                "SELECT COUNT(*) FROM agent_runs WHERE issue_id='{READY}' AND id<>'{}'",
                press.interactive_run
            ),
        )
        .await,
        0
    );
}

/// A task shell is not a Workflow chat and does not gate a campaign: the
/// press launches the child's Workflow run beside it.
#[tokio::test]
async fn parallel_press_launches_a_child_beside_a_task_shell_opened_mid_press() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return; // Pocock refuses parallel presses; see the Pocock mode test.
    }
    let press = press_while_launching(task_shell_request(READY)).await;
    let database = &press.database;

    assert_eq!(press.launched, [CHILD_A, CHILD_B, BLOCKED, READY]);
    assert_eq!(workflow_chat(database, &press.interactive_run).await, 0);
    assert_eq!(
        scalar(
            database,
            &format!(
                "SELECT COUNT(*) FROM agent_runs WHERE issue_id='{READY}' \
                 AND id<>'{}' AND workflow_chat=1",
                press.interactive_run
            ),
        )
        .await,
        1,
        "the campaign's own run on the child is its Workflow chat"
    );
}

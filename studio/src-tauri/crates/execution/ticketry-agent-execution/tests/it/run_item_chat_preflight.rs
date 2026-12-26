//! Run item's chat host check (the desktop command and the browser adapter's
//! route): a Run item whose run would go to a chat host that cannot take it
//! is refused with the chat code before any decision is recorded (D-10,
//! D-33), so nothing is spent and the person can pick another host.

use std::sync::Arc;

use sea_orm::ConnectionTrait;
use ticketry_agent_execution::{launch_run_item, RunItemRequest};
use ticketry_launch::ChatHostSlot;
use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};

use super::chat_host_fake::{down_slot, ready_slot};
use super::launch_delivery::SettlingCleanupRuntime;
use super::launch_delivery_routing::StartingRuntime;
use super::run_now_chat_preflight::{decisions, default_host, worktree_index};
use super::run_now_fixture::{fixture_with_chat_host, Fixture, IMPLEMENT, TASK};

/// The fixture's Story, already in Implement, where its binding runs an agent.
async fn in_implement(fixture: &Fixture) {
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET state_id = '{IMPLEMENT}' WHERE id = '{TASK}'"
        ))
        .await
        .unwrap();
}

async fn run_item(
    fixture: &Fixture,
    slot: ChatHostSlot,
    host: Option<RunHostKind>,
) -> Result<String, String> {
    let launch =
        TerminalLaunchService::new(fixture.database.clone(), Arc::new(StartingRuntime::default()))
            .with_chat_host(slot);
    let cleanup =
        TerminalCleanupService::new(fixture.database.clone(), Arc::new(SettlingCleanupRuntime));
    launch_run_item(
        &fixture.database,
        &launch,
        &cleanup,
        RunItemRequest {
            issue_id: TASK.to_owned(),
            host,
            ..Default::default()
        },
    )
    .await
    .map(|launched| launched.agent_run_id)
}

#[tokio::test]
async fn run_item_on_a_chat_host_that_cannot_take_it_refuses_before_recording() {
    // Chosen Chat, and the stored default with no choice: both refused.
    for (choice, stored) in [
        (Some(RunHostKind::T3Thread), "terminal"),
        (None, "t3_thread"),
    ] {
        let fixture = fixture_with_chat_host(None, ChatHostSlot::new()).await;
        in_implement(&fixture).await;
        default_host(&fixture, stored).await;
        let (slot, host) = down_slot();

        let refused = run_item(&fixture, slot, choice).await;

        assert_eq!(refused, Err("chat_host_unavailable".to_owned()), "{choice:?}/{stored}");
        assert_eq!(decisions(&fixture).await, 0, "no decision recorded");
        assert!(host.started().is_empty());
    }
}

#[tokio::test]
async fn run_item_in_chat_on_a_folder_that_is_not_a_checkout_refuses_before_recording() {
    let fixture = fixture_with_chat_host(None, ChatHostSlot::new()).await;
    in_implement(&fixture).await;
    // No worktree row, and the module folder is not a Git checkout (D-33).
    worktree_index(&fixture).await;
    let (slot, host) = ready_slot();

    let refused = run_item(&fixture, slot, Some(RunHostKind::T3Thread)).await;

    assert_eq!(refused, Err("chat_folder_not_a_checkout".to_owned()));
    assert_eq!(decisions(&fixture).await, 0, "no decision recorded");
    assert!(host.started().is_empty());
}

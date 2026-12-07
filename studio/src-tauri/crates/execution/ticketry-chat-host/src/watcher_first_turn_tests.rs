//! The watcher runs the first-turn check once, when a ticket chat's first T3
//! run reaches a final status; a Conversation is never checked.

use super::*;
use crate::first_turn_check::{FOLDER_MISMATCH, UNREACHED_REASON};

/// The fixture store gains the handshake columns the check reads.
async fn with_handshake_columns(fixture: &ChatFixture) {
    fixture
        .database
        .execute_unprepared(
            "ALTER TABLE agent_runs ADD COLUMN mcp_handshake_at TEXT;
             ALTER TABLE agent_runs ADD COLUMN mcp_handshake_cwd TEXT;",
        )
        .await
        .unwrap();
}

async fn launched_ticket(fixture: &ChatFixture, request: &str) -> (String, String) {
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = column(fixture, &run, "t3_thread_id").await.unwrap();
    (run, thread)
}

#[tokio::test]
async fn watcher_first_turn_without_a_handshake_says_unreached_once() {
    let fixture = ChatFixture::start_ticketed().await;
    with_handshake_columns(&fixture).await;
    let (run, thread) = launched_ticket(&fixture, "req-ticket").await;
    let watcher = Watcher::new(fixture.host.clone());

    set(
        &fixture,
        &thread,
        vec![turn(1, "running", 1, false)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "attention_reason").await,
        None,
        "first run still going"
    );

    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(
        column(&fixture, &run, "attention_reason").await.as_deref(),
        Some(UNREACHED_REASON)
    );
    assert_eq!(column(&fixture, &run, "ended_at").await, None, "not ended");

    // A later handshake and turn: the check does not run again.
    ticketry_runs::record_first_mcp_handshake(&fixture.database, &run, Some("/elsewhere"))
        .await
        .unwrap();
    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true), turn(2, "completed", 2, true)],
        vec![],
    );
    watcher.reconcile_once().await;
    assert_eq!(column(&fixture, &run, "ended_at").await, None);
}

#[tokio::test]
async fn watcher_first_turn_from_another_folder_ends_the_ticket_chat() {
    let fixture = ChatFixture::start_ticketed().await;
    with_handshake_columns(&fixture).await;
    let (run, thread) = launched_ticket(&fixture, "req-ticket").await;
    let elsewhere = tempfile::tempdir().unwrap();
    ticketry_runs::record_first_mcp_handshake(
        &fixture.database,
        &run,
        Some(elsewhere.path().to_str().unwrap()),
    )
    .await
    .unwrap();

    set(
        &fixture,
        &thread,
        vec![turn(1, "completed", 1, true)],
        vec![],
    );
    Watcher::new(fixture.host.clone()).reconcile_once().await;
    assert!(column(&fixture, &run, "ended_at").await.is_some());
    assert_eq!(
        column(&fixture, &run, "error").await.as_deref(),
        Some(FOLDER_MISMATCH)
    );
    assert_eq!(events(&fixture, &run, "agent_run.terminal").await, 1);
}

#[tokio::test]
async fn watcher_first_turn_in_the_worktree_and_conversations_change_nothing() {
    let fixture = ChatFixture::start_ticketed().await;
    with_handshake_columns(&fixture).await;
    let (ticket, ticket_thread) = launched_ticket(&fixture, "req-ticket").await;
    let resolved = std::path::Path::new(&fixture.folder())
        .canonicalize()
        .unwrap();
    ticketry_runs::record_first_mcp_handshake(
        &fixture.database,
        &ticket,
        Some(resolved.to_str().unwrap()),
    )
    .await
    .unwrap();
    let (conversation, conversation_thread) = launched(&fixture, "req-chat").await;

    for thread in [&ticket_thread, &conversation_thread] {
        set(
            &fixture,
            thread,
            vec![turn(1, "completed", 1, true)],
            vec![],
        );
    }
    Watcher::new(fixture.host.clone()).reconcile_once().await;
    for run in [&ticket, &conversation] {
        assert_eq!(
            column(&fixture, run, "attention_reason").await,
            None,
            "{run}"
        );
        assert_eq!(column(&fixture, run, "ended_at").await, None, "{run}");
        assert_eq!(
            column(&fixture, run, "lifecycle_state").await.as_deref(),
            Some("turn_complete")
        );
    }
}

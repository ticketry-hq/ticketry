//! A run's thread renames land in the order its ticket moved (CDN-3654).
//! A rename to a slow chat server can take tens of seconds while passes run
//! every few seconds, so a run's renames go one at a time and the latest
//! title asked for wins: a quick second move never lands before the first
//! and leaves the older state in the title.

use std::time::Duration;

use ticketry_work_management::{create_transition, NewTransition};

use super::thread_retitle_on_transition::{
    rename, workflow_revision, Moves, CHAT_RUN, DONE, IMPLEMENTATION, TODO,
};

/// The ticket can move back from Done to Todo.
async fn with_back_edge() -> Moves {
    let moves = Moves::with_chat(false).await;
    create_transition(
        moves.database(),
        NewTransition {
            issue_type_id: IMPLEMENTATION.into(),
            from_state_id: DONE.into(),
            to_state_id: TODO.into(),
            agent_allowed: true,
            handoff: false,
            workflow_revision: workflow_revision(moves.database()).await,
        },
    )
    .await
    .unwrap();
    moves
}

/// Time for a rename sent side by side, as before CDN-3654, to land.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn a_slow_first_rename_and_a_fast_second_leave_the_second_title() {
    let moves = with_back_edge().await;
    let (entered, release) = moves.host.slow_next_rename();

    moves.move_to(DONE).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);
    entered.notified().await;

    moves.move_to(TODO).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);
    settle().await;
    assert!(
        moves.host.renames.lock().unwrap().is_empty(),
        "the second rename waits for the first to finish"
    );

    release.notify_one();
    assert_eq!(
        moves.host.renamed(2).await,
        [rename("Done"), rename("Todo")],
        "the title ends on the ticket's current state"
    );
    settle().await;
    assert_eq!(moves.host.renamed(3).await.len(), 2, "nothing more is sent");
}

#[tokio::test]
async fn titles_asked_for_behind_a_slow_rename_send_only_the_latest() {
    let moves = with_back_edge().await;
    let (entered, release) = moves.host.slow_next_rename();

    moves.move_to(DONE).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);
    entered.notified().await;
    moves.move_to(TODO).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);
    moves.move_to(DONE).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);

    release.notify_one();
    assert_eq!(
        moves.host.renamed(2).await,
        [rename("Done"), rename("Done")],
        "the Todo title was replaced before it was sent"
    );
    settle().await;
    assert_eq!(moves.host.renamed(3).await.len(), 2);
}

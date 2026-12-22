//! Restarting Ticketry renames no live ticket thread by itself (CDN-3653).
//! Only moves committed after the reconciliation service was built rename,
//! so a title set by hand in T3, a thread named in an older format, and a
//! ticket renamed without a move keep their thread's title until the
//! ticket's next transition.

use sea_orm::ConnectionTrait;
use ticketry_agent_execution::ExecutionReconciliationService;
use ticketry_work_management::{create_transition, LaunchPolicyResolver, NewTransition};

use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD as TASK;
use super::thread_retitle_on_transition::{
    workflow_revision, Moves, CHAT_RUN, DONE, IMPLEMENTATION, TODO,
};

impl Moves {
    /// Ticketry restarts: a new reconciliation service over the same store
    /// and chat host, with nothing handled in memory.
    fn restart(&mut self) {
        self.reconciliation = ExecutionReconciliationService::with_cleanup(
            self.database().clone(),
            LaunchPolicyResolver::new(self.database().clone()),
            self.launch.clone(),
            self.cleanup.clone(),
        );
    }
}

#[tokio::test]
async fn a_restart_renames_no_live_thread_until_the_ticket_moves_again() {
    let mut moves = Moves::with_chat(false).await;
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
    // A move committed before this run of Ticketry, an hour ago.
    moves.move_to(DONE).await;
    moves
        .database()
        .execute_unprepared(&format!(
            "UPDATE worktracker_transitionoccurrence \
             SET committed_at = datetime('now', '-1 hour') WHERE issue_id = '{TASK}'"
        ))
        .await
        .unwrap();

    moves.restart();
    assert!(
        moves.pass().await.is_empty(),
        "a move from before the restart renames nothing"
    );
    assert!(moves.pass().await.is_empty());
    assert!(moves.host.renames.lock().unwrap().is_empty());

    moves.move_to(TODO).await;
    assert_eq!(moves.pass().await, [CHAT_RUN], "a move after it renames");
    let renamed = moves.host.renamed(1).await;
    assert_eq!(renamed.len(), 1);
    assert_eq!(renamed[0].0, CHAT_RUN);
    assert!(moves.pass().await.is_empty(), "one rename per move");
}

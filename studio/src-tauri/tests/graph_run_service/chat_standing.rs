//! A Graph Run waits for a chat run's confirmed end: a retry of a child
//! whose chat run is Ending or Unknown is refused `previous_run_unconfirmed`,
//! and a serial frontier holding such a run does not advance (D-14). With no
//! chat host installed Ticketry's own row decides: an ended chat run is over,
//! and a live one holds the frontier with the reason `chat_host_unavailable`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseTransaction};
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

use super::*;

/// A chat host that answers each run's standing as scripted and does not
/// take ticket launches, so every child still launches on the terminal.
#[derive(Default)]
struct StandingHost {
    standings: Mutex<HashMap<String, RunStanding>>,
}

impl StandingHost {
    fn set(&self, run: &str, standing: RunStanding) {
        self.standings
            .lock()
            .unwrap()
            .insert(run.to_owned(), standing);
    }
}

#[async_trait]
impl LaunchPreparationParticipant for StandingHost {
    async fn prepare_in(
        &self,
        _: &DatabaseTransaction,
        _: &LaunchIntent,
        _: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for StandingHost {
    fn accepts_ticket_launches(&self) -> bool {
        false
    }
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, _: ChatStartRequest) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn end_and_confirm(&self, _: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn live_runs(&self, _: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, run: &str) -> Result<RunStanding, RunHostError> {
        self.standings
            .lock()
            .unwrap()
            .get(run)
            .copied()
            .ok_or(RunHostError::Unavailable)
    }
    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

fn chat_service(database: &DatabaseConnection) -> (GraphRunService, Arc<StandingHost>) {
    let host = Arc::new(StandingHost::default());
    let slot = ChatHostSlot::new();
    slot.install(host.clone());
    let terminal =
        launch_service(database.clone(), Arc::new(Runtime::default())).with_chat_host(slot);
    (service_with_terminal(database, terminal), host)
}

/// Makes the claimed run a chat run whose end is recorded. Its launch
/// effect stays applied and it has no session row, so only the host's
/// standing decides.
async fn end_as_chat_run(database: &DatabaseConnection, run: &str) {
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET host='t3_thread', ended_at='2026-12-08 10:00:00', status='failed' WHERE id='{run}'; \
             DELETE FROM agent_terminal_sessions WHERE agent_run_id='{run}'"
        ))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_chat_runs_retry_waits_until_its_host_reports_ended() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{CHILD_B}','{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    let (service, host) = chat_service(&database);
    let request = GraphRunRequest {
        root_id: TASK_ID.to_owned(),
        access: GraphAccess::project(PROJECT_ID),
        mode: None,
        provider_override: None,
    };
    service.create_or_press(request.clone()).await.unwrap();
    let first = claim_tuple(&database, CHILD_A).await;
    end_as_chat_run(&database, &first.1).await;

    for standing in [RunStanding::Ending, RunStanding::Unknown] {
        host.set(&first.1, standing);
        let refused = service.create_or_press(request.clone()).await.unwrap_err();
        assert_eq!(
            refused.code_str(),
            "previous_run_unconfirmed",
            "{standing:?}"
        );
        assert_eq!(claim_tuple(&database, CHILD_A).await, first);
    }

    host.set(&first.1, RunStanding::Ended);
    let retried = service.create_or_press(request).await.unwrap();
    assert_eq!(task_ids(&retried), [CHILD_A]);
    let second = claim_tuple(&database, CHILD_A).await;
    assert_eq!(second.3, 2);
    assert_ne!(second.1, first.1);
}

#[tokio::test]
async fn a_serial_frontier_holds_while_its_chat_run_is_ending() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    let (service, host) = chat_service(&database);
    let first = service
        .create_or_press(GraphRunRequest {
            root_id: TASK_ID.to_owned(),
            access: GraphAccess::project(PROJECT_ID),
            mode: Some(ExecutionMode::Serial),
            provider_override: None,
        })
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A]);
    let claim = claim_tuple(&database, CHILD_A).await;
    // A chat child still at work holds the frontier; no chat run is named.
    as_chat_run(&database, &claim.1, false).await;
    host.set(&claim.1, RunStanding::Live);
    let working = service.advance(TASK_ID).await.unwrap();
    assert!(working.launched.is_empty());
    assert_eq!(working.frontier_held_by, None);
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id='{CHILD_A}'"
        ))
        .await
        .unwrap();
    end_as_chat_run(&database, &claim.1).await;

    host.set(&claim.1, RunStanding::Ending);
    let held = service.advance(TASK_ID).await.unwrap();
    assert!(held.launched.is_empty());
    assert_eq!(
        held.frontier_held_by,
        Some(format!("previous_run_unconfirmed:{}", claim.1))
    );

    host.set(&claim.1, RunStanding::Ended);
    let advanced = service.advance(TASK_ID).await.unwrap();
    assert_eq!(
        advanced
            .launched
            .iter()
            .map(|child| child.task_id.as_str())
            .collect::<Vec<_>>(),
        [CHILD_B]
    );
}

/// The claimed run as a chat run with no terminal session, live or ended.
async fn as_chat_run(database: &DatabaseConnection, run: &str, ended: bool) {
    let ended_at = if ended {
        "'2026-12-08 10:00:00'"
    } else {
        "NULL"
    };
    let status = if ended { "failed" } else { "running" };
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET host='t3_thread', ended_at={ended_at}, status='{status}' WHERE id='{run}'; \
             DELETE FROM agent_terminal_sessions WHERE agent_run_id='{run}'"
        ))
        .await
        .unwrap();
}

#[tokio::test]
async fn without_a_chat_host_a_live_chat_run_is_kept_and_an_ended_one_retried() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{CHILD_B}','{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    let service = service(&database);
    let request = GraphRunRequest {
        root_id: TASK_ID.to_owned(),
        access: GraphAccess::project(PROJECT_ID),
        mode: None,
        provider_override: None,
    };
    service.create_or_press(request.clone()).await.unwrap();
    let first = claim_tuple(&database, CHILD_A).await;

    // Live with no host to stop it: still at work, so pressing launches
    // nothing and leaves the claim alone, every time.
    as_chat_run(&database, &first.1, false).await;
    for _ in 0..2 {
        let pressed = service.create_or_press(request.clone()).await.unwrap();
        assert!(pressed.launched.is_empty());
        assert_eq!(claim_tuple(&database, CHILD_A).await, first);
    }

    // Ended in Ticketry's own row: over, with no host to ask.
    as_chat_run(&database, &first.1, true).await;
    let retried = service.create_or_press(request).await.unwrap();
    assert_eq!(task_ids(&retried), [CHILD_A]);
    let second = claim_tuple(&database, CHILD_A).await;
    assert_eq!(second.3, 2);
    assert_ne!(second.1, first.1);
}

#[tokio::test]
async fn without_a_chat_host_a_live_chat_run_holds_the_frontier_and_says_why() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    let service = service(&database);
    let first = service
        .create_or_press(GraphRunRequest {
            root_id: TASK_ID.to_owned(),
            access: GraphAccess::project(PROJECT_ID),
            mode: Some(ExecutionMode::Serial),
            provider_override: None,
        })
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A]);
    let claim = claim_tuple(&database, CHILD_A).await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id='{CHILD_A}'"
        ))
        .await
        .unwrap();
    as_chat_run(&database, &claim.1, false).await;

    for _ in 0..2 {
        let held = service.advance(TASK_ID).await.unwrap();
        assert!(held.launched.is_empty());
        assert_eq!(
            held.frontier_held_by,
            Some(format!("chat_host_unavailable:{}", claim.1))
        );
    }

    // A person's End needs no host; the frontier then moves on.
    as_chat_run(&database, &claim.1, true).await;
    let advanced = service.advance(TASK_ID).await.unwrap();
    assert_eq!(advanced.frontier_held_by, None);
    assert_eq!(
        advanced
            .launched
            .iter()
            .map(|child| child.task_id.as_str())
            .collect::<Vec<_>>(),
        [CHILD_B]
    );
}

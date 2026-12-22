//! A handoff edge continued in the work item's live chat run (D-18, D-29).
//! The destination prompt goes to the chat host under the root Automation
//! Attempt's key. `InFlight` leaves the decision pending and the attempt
//! unsettled for the next pass; `Sent` settles it once; `Rejected` and an
//! error before journaling spend the decision.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use sea_orm::{ConnectionTrait, DatabaseConnection};
use ticketry_agent_execution::{execute_launch_delivery as execute, LaunchedRun};
use ticketry_launch::{Delivery, RunHostError};
use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{pending, record, CallerScope, LaunchPolicyDecision};

use super::chat_host_fake::{ready_slot, FakeChatRunHost};
use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD;
use super::launch_delivery::{count, decision, SettlingCleanupRuntime};
use super::launch_delivery_routing::{delivery_store, StartingRuntime};

const CHAT_RUN: &str = "chat-incumbent";
const ROOT: &str = "a4000000000000000000000000000001";
const CHILD: &str = "a4000000000000000000000000000002";
const TRANSITION: &str = "b4000000000000000000000000000001";

struct Handoff {
    directory: tempfile::TempDir,
    database: DatabaseConnection,
    host: Arc<FakeChatRunHost>,
    launch: TerminalLaunchService,
    cleanup: TerminalCleanupService,
}

impl Handoff {
    /// A store whose claimed child has a live chat run in the task's
    /// checkout and a pending root Automation Attempt.
    async fn start() -> Self {
        Self::start_with(true).await
    }

    /// `installed`: whether the launch service has the chat host at all.
    async fn start_with(installed: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let database = delivery_store(directory.path()).await;
        let (slot, host) = ready_slot();
        let mut launch =
            TerminalLaunchService::new(database.clone(), Arc::new(StartingRuntime::default()));
        if installed {
            launch = launch.with_chat_host(slot);
        }
        let cleanup =
            TerminalCleanupService::new(database.clone(), Arc::new(SettlingCleanupRuntime));
        let handoff = Self {
            directory,
            database,
            host,
            launch,
            cleanup,
        };
        handoff.chat_run().await;
        handoff.attempt(ROOT, "pending", None).await;
        handoff
    }

    async fn chat_run(&self) {
        let cwd = self.directory.path().display();
        self.database
            .execute_unprepared(&format!(
                "INSERT INTO agent_runs (id,ticket_seq,status,started_at,cwd,scope,issue_id,\
                 agent,host) VALUES ('{CHAT_RUN}',9101,'running','2026-12-08T09:00:00Z',\
                 '{cwd}','task','{CLAIMED_CHILD}','claude','t3_thread')"
            ))
            .await
            .unwrap();
    }

    /// An Automation Attempt on the transition; a Retry child names `ROOT`.
    async fn attempt(&self, id: &str, status: &str, retry_of: Option<&str>) {
        let lineage = retry_of.map_or("NULL,NULL".to_owned(), |root| format!("'{root}','{root}'"));
        let state = decision().state_id;
        self.database
            .execute_unprepared(&format!(
                "INSERT INTO automation_attempts (id,transition_id,issue_id,from_state_id,\
                 to_state_id,workflow_revision,status,retryable,retry_of_id,root_attempt_id,\
                 created_at,updated_at) VALUES ('{id}','{TRANSITION}','{CLAIMED_CHILD}',\
                 '{state}','{state}',0,'{status}',1,{lineage},CURRENT_TIMESTAMP,\
                 CURRENT_TIMESTAMP)"
            ))
            .await
            .unwrap();
    }

    /// The handoff decision: auto-start on the transition, or a Retry of
    /// `CHILD`.
    async fn decision(&self, decision_id: &str, scope: CallerScope) -> LaunchPolicyDecision {
        let idempotency_key = match scope {
            CallerScope::Retry => CHILD,
            _ => TRANSITION,
        };
        let decision = LaunchPolicyDecision {
            decision_id: decision_id.to_owned(),
            caller_scope: scope,
            idempotency_key: idempotency_key.to_owned(),
            handoff: true,
            host: None,
            provider: "claude".to_owned(),
            ..decision()
        };
        record(&self.database, &decision).await.unwrap()
    }

    async fn deliver(&self, decision: &LaunchPolicyDecision) -> Result<LaunchedRun, String> {
        execute(&self.database, &self.launch, &self.cleanup, decision).await
    }

    async fn is_pending(&self, decision_id: &str) -> bool {
        pending(&self.database, 100)
            .await
            .unwrap()
            .iter()
            .any(|decision| decision.decision_id == decision_id)
    }

    async fn attempt_is(&self, id: &str, status: &str, extra: &str) -> bool {
        count(
            &self.database,
            &format!(
                "SELECT COUNT(*) AS count FROM automation_attempts \
                 WHERE id = '{id}' AND status = '{status}' {extra}"
            ),
        )
        .await
            == 1
    }

    async fn attempts(&self) -> i64 {
        count(
            &self.database,
            "SELECT COUNT(*) AS count FROM automation_attempts",
        )
        .await
    }
}

fn continued() -> LaunchedRun {
    LaunchedRun {
        agent_run_id: CHAT_RUN.to_owned(),
        provider: Some("claude".to_owned()),
        host: RunHostKind::T3Thread,
    }
}

/// The S4 gate on the handoff: a follow-up still in flight (its dispatch
/// reply was lost) leaves the decision for the next pass; once the host
/// answers Sent under the same key, the attempt settles once, continued, and
/// no Retry is offered.
#[tokio::test]
async fn an_in_flight_follow_up_stays_pending_then_settles_once_when_sent() {
    let handoff = Handoff::start().await;
    handoff
        .host
        .answer([Ok(Delivery::InFlight), Ok(Delivery::Sent)]);
    let decision = handoff
        .decision("decision-chat-handoff", CallerScope::AutoStart)
        .await;

    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));
    assert!(handoff.is_pending("decision-chat-handoff").await);
    assert!(handoff.attempt_is(ROOT, "pending", "").await, "unsettled");

    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));
    assert!(!handoff.is_pending("decision-chat-handoff").await);
    assert!(
        handoff
            .attempt_is(
                ROOT,
                "succeeded",
                &format!("AND delivery_mode = 'continued' AND agent_run_id = '{CHAT_RUN}'")
            )
            .await
    );
    assert_eq!(
        handoff.host.delivery_keys(),
        [ROOT, ROOT],
        "one key throughout"
    );
    assert_eq!(handoff.attempts().await, 1, "no Retry");
    assert!(handoff.host.started().is_empty() && handoff.host.ended().is_empty());
}

#[tokio::test]
async fn a_retry_child_delivers_under_its_roots_key() {
    let handoff = Handoff::start().await;
    handoff
        .database
        .execute_unprepared(&format!(
            "UPDATE automation_attempts SET status = 'failed' WHERE id = '{ROOT}'"
        ))
        .await
        .unwrap();
    handoff.attempt(CHILD, "pending", Some(ROOT)).await;
    handoff.host.answer([Ok(Delivery::Sent)]);
    let decision = handoff
        .decision("decision-chat-retry", CallerScope::Retry)
        .await;

    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));

    assert_eq!(handoff.host.delivery_keys(), [ROOT]);
    assert!(handoff.attempt_is(CHILD, "succeeded", "").await);
}

#[tokio::test]
async fn a_rejected_follow_up_spends_the_decision_and_offers_no_retry() {
    let handoff = Handoff::start().await;
    handoff.host.answer([Ok(Delivery::Rejected)]);
    let decision = handoff
        .decision("decision-chat-rejected", CallerScope::AutoStart)
        .await;

    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));

    assert!(!handoff.is_pending("decision-chat-rejected").await);
    assert!(
        handoff
            .attempt_is(ROOT, "failed", "AND retryable = 0")
            .await
    );
}

#[tokio::test]
async fn an_error_before_journaling_spends_the_decision_and_settles_retryable() {
    let handoff = Handoff::start().await;
    handoff.host.answer([Err(RunHostError::Unavailable)]);
    let decision = handoff
        .decision("decision-chat-down", CallerScope::AutoStart)
        .await;

    assert!(handoff.deliver(&decision).await.is_err());

    assert!(!handoff.is_pending("decision-chat-down").await);
    assert!(
        handoff
            .attempt_is(ROOT, "failed", "AND retryable = 1")
            .await
    );
    assert!(handoff.host.started().is_empty(), "no fresh launch");
}

/// D-34: with no chat host installed, the key's journal row answers for the
/// follow-up. A row still pending may already have reached the thread, so
/// the decision stays pending and no Retry is offered; once the row is
/// accepted the attempt settles continued.
#[tokio::test]
async fn without_a_chat_host_a_journaled_follow_up_is_answered_from_its_row() {
    let handoff = Handoff::start_with(false).await;
    ticketry_runs::install_chat_journal_schema(&handoff.database)
        .await
        .unwrap();
    handoff
        .database
        .execute_unprepared(&format!(
            "INSERT INTO t3_thread_commands (command_id, agent_run_id, kind, thread_id, \
             payload_digest, state, created_at, delivery_key) VALUES ('command-keyed', \
             '{CHAT_RUN}', 'dispatch_message', 'thread-keyed', 'digest', 'pending', \
             '2026-12-08T09:30:00Z', '{ROOT}')"
        ))
        .await
        .unwrap();
    let decision = handoff
        .decision("decision-chat-hostless", CallerScope::AutoStart)
        .await;

    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));
    assert!(
        handoff.is_pending("decision-chat-hostless").await,
        "not spent"
    );
    assert!(
        handoff.attempt_is(ROOT, "pending", "").await,
        "no failure, no Retry"
    );

    handoff
        .database
        .execute_unprepared("UPDATE t3_thread_commands SET state = 'accepted'")
        .await
        .unwrap();
    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));
    assert!(!handoff.is_pending("decision-chat-hostless").await);
    assert!(
        handoff
            .attempt_is(ROOT, "succeeded", "AND delivery_mode = 'continued'")
            .await
    );
    assert_eq!(handoff.attempts().await, 1, "no Retry");
    assert!(
        handoff.host.deliveries.lock().unwrap().is_empty(),
        "never asked a host"
    );
}

/// A person's Run press into the running chat (CDN-3634) is recorded as an
/// Interactive handoff with no Automation Attempt: its follow-up is queued
/// behind any turn in progress under the decision's own key, and a replay of
/// the undelivered decision continues the same chat under that key instead
/// of ending it.
#[tokio::test]
async fn a_run_press_queues_its_follow_up_under_its_decision_and_a_replay_keeps_the_chat() {
    let handoff = Handoff::start().await;
    handoff
        .host
        .answer([Ok(Delivery::InFlight), Ok(Delivery::Sent)]);
    let decision = handoff
        .decision("decision-run-press", CallerScope::Interactive)
        .await;

    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));
    assert!(
        handoff.is_pending("decision-run-press").await,
        "replayed later"
    );
    assert_eq!(handoff.deliver(&decision).await, Ok(continued()));
    assert!(!handoff.is_pending("decision-run-press").await);

    assert_eq!(
        handoff.host.delivery_keys(),
        ["decision-run-press", "decision-run-press"]
    );
    assert_eq!(
        handoff.host.queued.load(Ordering::SeqCst),
        2,
        "never waits for idle"
    );
    assert!(handoff.host.started().is_empty() && handoff.host.ended().is_empty());
    assert!(
        handoff.attempt_is(ROOT, "pending", "").await,
        "the move's attempt is not the press's"
    );
}

//! Replacement ends a Work Item's live runs on both hosts before the next
//! agent starts: a chat incumbent is ended and its host must confirm its T3
//! work stopped; one that does not confirm, or whose host is down, settles
//! `previous_run_unconfirmed` and nothing starts. With no chat host installed
//! a live one refuses `chat_host_unavailable` without being ended, until a
//! person ends it. Terminal recovery never starts the destination meanwhile.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use sea_orm::{ConnectionTrait, DatabaseConnection};
use ticketry_agent_execution::execute_launch_delivery as execute;
use ticketry_launch::{ChatHostSlot, RunStanding};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, CallerScope, LaunchPolicyDecision};

use super::chat_host_fake::{down_slot, ready_slot};
use super::launch_delivery::execution_legacy_fixture::{CLAIMED_CHILD, MODULE, PROJECT};
use super::launch_delivery::{count, decision, SettlingCleanupRuntime};
use super::launch_delivery_routing::{delivery_store, StartingRuntime};

struct Delivery {
    _directory: tempfile::TempDir,
    database: DatabaseConnection,
    runtime: Arc<StartingRuntime>,
    launch: TerminalLaunchService,
    cleanup: TerminalCleanupService,
}

impl Delivery {
    async fn start(slot: Option<ChatHostSlot>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let database = delivery_store(directory.path()).await;
        ticketry_runs::install_chat_journal_schema(&database)
            .await
            .unwrap();
        let runtime = Arc::new(StartingRuntime::default());
        let mut launch = TerminalLaunchService::new(database.clone(), runtime.clone());
        if let Some(slot) = slot {
            launch = launch.with_chat_host(slot);
        }
        let cleanup =
            TerminalCleanupService::new(database.clone(), Arc::new(SettlingCleanupRuntime));
        Self {
            _directory: directory,
            database,
            runtime,
            launch,
            cleanup,
        }
    }

    /// A chat run on the claimed child. The decision names the child by the
    /// same compact id; `agent_runs.issue_id` references the Work Item row.
    async fn chat_run(&self, run: &str, seq: u32, ended: bool) {
        let ended_at = if ended {
            "'2026-12-08T10:00:00Z'"
        } else {
            "NULL"
        };
        let issue = CLAIMED_CHILD;
        self.database
            .execute_unprepared(&format!(
                "INSERT INTO agent_runs (id,ticket_seq,status,started_at,ended_at,cwd,scope,\
                 issue_id,agent,host,workflow_chat) VALUES ('{run}',{seq},'running','2026-12-08T09:00:00Z',\
                 {ended_at},'/tmp','task','{issue}','claude','t3_thread',1)"
            ))
            .await
            .unwrap();
    }

    async fn deliver(
        &self,
        decision_id: &str,
    ) -> Result<ticketry_agent_execution::LaunchedRun, String> {
        let decision = LaunchPolicyDecision {
            chat_environment_id: None,
            decision_id: decision_id.to_owned(),
            idempotency_key: format!("key-{decision_id}"),
            caller_scope: CallerScope::Subtree,
            ..decision()
        };
        record(&self.database, &decision).await.unwrap();
        execute(&self.database, &self.launch, &self.cleanup, &decision).await
    }

    fn started(&self) -> bool {
        self.runtime.running.load(Ordering::SeqCst)
    }

    async fn ended_at_recorded(&self, run: &str) -> bool {
        count(
            &self.database,
            &format!(
                "SELECT COUNT(*) AS count FROM agent_runs WHERE id = '{run}' AND ended_at IS NOT NULL"
            ),
        )
        .await
            == 1
    }
}

#[tokio::test]
async fn a_chat_incumbent_is_ended_and_confirmed_then_the_terminal_agent_starts() {
    let (slot, host) = ready_slot();
    let delivery = Delivery::start(Some(slot)).await;
    delivery.chat_run("chat-live", 9001, false).await;

    let launched = delivery.deliver("decision-chat-1").await.unwrap();

    assert_eq!(launched.host, ticketry_runs::RunHostKind::Terminal);
    assert_eq!(host.ended(), ["chat-live"]);
    assert!(delivery.ended_at_recorded("chat-live").await);
}

#[tokio::test]
async fn an_unconfirmed_chat_incumbent_starts_nothing_until_its_host_confirms() {
    let (slot, host) = ready_slot();
    host.hold("chat-held");
    let delivery = Delivery::start(Some(slot)).await;
    delivery.chat_run("chat-held", 9002, false).await;

    assert_eq!(
        delivery.deliver("decision-held-1").await.unwrap_err(),
        "previous_run_unconfirmed"
    );
    assert!(!delivery.started());
    assert!(delivery.ended_at_recorded("chat-held").await);
    // Still unconfirmed: the ended run is taken up again, still nothing starts.
    assert_eq!(
        delivery.deliver("decision-held-2").await.unwrap_err(),
        "previous_run_unconfirmed"
    );
    assert!(!delivery.started());

    host.confirm("chat-held");
    delivery.deliver("decision-held-3").await.unwrap();
    assert!(delivery.started());
    assert_eq!(host.ended(), ["chat-held", "chat-held", "chat-held"]);
}

#[tokio::test]
async fn a_chat_host_that_is_down_leaves_the_incumbent_unconfirmed() {
    let (slot, _host) = down_slot();
    let down = Delivery::start(Some(slot)).await;
    down.chat_run("chat-down", 9003, false).await;
    assert_eq!(
        down.deliver("decision-down").await.unwrap_err(),
        "previous_run_unconfirmed"
    );
    assert!(!down.started());
}

/// No chat host installed: a live chat run is refused the same way every
/// time, never ended by replacement; a person's End needs no host and
/// releases the item.
#[tokio::test]
async fn without_a_chat_host_a_live_chat_run_refuses_alike_until_a_person_ends_it() {
    let absent = Delivery::start(None).await;
    absent.chat_run("chat-absent", 9004, false).await;
    for decision in ["decision-absent-1", "decision-absent-2"] {
        assert_eq!(
            absent.deliver(decision).await.unwrap_err(),
            "chat_host_unavailable"
        );
        assert!(!absent.started());
        assert!(!absent.ended_at_recorded("chat-absent").await);
    }

    ticketry_runs::end_chat_run(
        &absent.database,
        "chat-absent",
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    absent.deliver("decision-absent-3").await.unwrap();
    assert!(absent.started());
}

/// D-34: with no chat host, the live chat run's refusal is decided before
/// any terminal incumbent is touched, so a refused replacement leaves the
/// item's terminal agent running.
#[tokio::test]
async fn without_a_chat_host_a_refused_replacement_leaves_the_terminal_agent_running() {
    let absent = Delivery::start(None).await;
    absent.chat_run("chat-beside", 9010, false).await;
    let terminal = uuid::Uuid::new_v4().to_string();
    let name = ticketry_terminal::PersistedSessionName::for_agent_run(&terminal)
        .unwrap()
        .into_string();
    absent
        .database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, cwd, workflow_chat) \
             VALUES ('{terminal}', '{CLAIMED_CHILD}', 'claude', 'running', \
             '2026-12-08 09:00:00', 'task', '/tmp', 1); \
             INSERT INTO agent_terminal_sessions (agent_run_id, tmux_session_name, task_id, \
             module_id, project_id, created_at, scope, agent) VALUES ('{terminal}', '{name}', \
             '{CLAIMED_CHILD}', '{MODULE}', '{PROJECT}', '2026-12-08 09:00:00', 'task', 'claude');"
        ))
        .await
        .unwrap();

    assert_eq!(
        absent.deliver("decision-beside").await.unwrap_err(),
        "chat_host_unavailable"
    );

    assert!(
        !absent.ended_at_recorded(&terminal).await,
        "terminal agent left running"
    );
    assert_eq!(
        count(
            &absent.database,
            &format!(
                "SELECT COUNT(*) AS count FROM agent_terminal_sessions \
                 WHERE agent_run_id = '{terminal}' AND runtime_cleanup_pending = 0"
            ),
        )
        .await,
        1
    );
    assert!(!absent.started());
}

/// Recovery leaves the destination's prepared launch to the delivery that is
/// still ending the incumbent, and a failed replacement settles it failed:
/// no recovery pass ever starts a second agent on the item.
#[tokio::test]
async fn terminal_recovery_never_starts_a_launch_whose_incumbent_is_not_ended() {
    let (slot, host) = ready_slot();
    host.hold("chat-slow");
    let (entered, release) = host.gate_next_end();
    let delivery = Delivery::start(Some(slot)).await;
    delivery.chat_run("chat-slow", 9008, false).await;
    let decision = LaunchPolicyDecision {
        chat_environment_id: None,
        decision_id: "decision-slow".to_owned(),
        idempotency_key: "key-decision-slow".to_owned(),
        caller_scope: CallerScope::Subtree,
        ..decision()
    };
    record(&delivery.database, &decision).await.unwrap();

    let (delivered, ()) = tokio::join!(
        execute(
            &delivery.database,
            &delivery.launch,
            &delivery.cleanup,
            &decision
        ),
        async {
            tokio::time::timeout(std::time::Duration::from_secs(30), entered.notified())
                .await
                .expect("the delivery reached the incumbent's end");
            // The end is still being confirmed; the destination is prepared.
            assert_eq!(
                count(
                    &delivery.database,
                    "SELECT COUNT(*) AS count FROM runs_launch_effects WHERE state = 'prepared'",
                )
                .await,
                1
            );
            let report = delivery.launch.reconcile().await.unwrap();
            assert_eq!(report.applied, 0, "{report:?}");
            assert!(!delivery.started());
            release.notify_one();
        }
    );
    assert_eq!(delivered.unwrap_err(), "previous_run_unconfirmed");
    assert_eq!(
        count(
            &delivery.database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects \
             WHERE state = 'failed' AND last_error_code = 'previous_run_unconfirmed'",
        )
        .await,
        1
    );

    // The end was never confirmed: still nothing to recover.
    let report = delivery.launch.reconcile().await.unwrap();
    assert_eq!(report.applied, 0, "{report:?}");
    assert!(!delivery.started());
}

/// A replacement that settles its destination failed can be interrupted
/// after taking the effect's lease (D-34). The lease that expires with no
/// outcome must not hand terminal recovery a launch to start: recovery
/// leaves the effect to the policy delivery, which settles it failed.
#[tokio::test]
async fn terminal_recovery_never_starts_a_destination_a_failed_replacement_left_leased() {
    let (slot, host) = ready_slot();
    host.hold("chat-stuck");
    let (entered, release) = host.gate_next_end();
    let delivery = Delivery::start(Some(slot)).await;
    delivery.chat_run("chat-stuck", 9009, false).await;
    let decision = LaunchPolicyDecision {
        chat_environment_id: None,
        decision_id: "decision-stuck".to_owned(),
        idempotency_key: "key-decision-stuck".to_owned(),
        caller_scope: CallerScope::Subtree,
        ..decision()
    };
    record(&delivery.database, &decision).await.unwrap();

    let (delivered, ()) = tokio::join!(
        execute(
            &delivery.database,
            &delivery.launch,
            &delivery.cleanup,
            &decision
        ),
        async {
            tokio::time::timeout(std::time::Duration::from_secs(30), entered.notified())
                .await
                .expect("the delivery reached the incumbent's end");
            // An earlier settle took the lease and stopped before recording
            // an outcome; its lease has since expired.
            delivery
                .database
                .execute_unprepared(
                    "UPDATE runs_launch_effects SET state = 'leased', \
                     lease_owner = 'replacement-failed:' || agent_run_id, \
                     lease_expires_at = '2000-01-01 00:00:00' WHERE state = 'prepared'",
                )
                .await
                .unwrap();
            let report = delivery.launch.reconcile().await.unwrap();
            assert_eq!(report.applied, 0, "{report:?}");
            assert!(!delivery.started());
            release.notify_one();
        }
    );
    assert_eq!(delivered.unwrap_err(), "previous_run_unconfirmed");
    assert_eq!(
        count(
            &delivery.database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects \
             WHERE state = 'failed' AND last_error_code = 'previous_run_unconfirmed'",
        )
        .await,
        1,
        "the expired lease is settled, not left for recovery"
    );
    let report = delivery.launch.reconcile().await.unwrap();
    assert_eq!(report.applied, 0, "{report:?}");
    assert!(!delivery.started());
}

/// A build without a chat host can never confirm an ended chat run's
/// cleanup, so only a live one blocks; an ended one does not hold the item.
#[tokio::test]
async fn without_a_chat_host_an_ended_chat_run_does_not_block_the_start() {
    let delivery = Delivery::start(None).await;
    delivery.chat_run("chat-ended", 9007, true).await;

    delivery.deliver("decision-no-host").await.unwrap();

    assert!(delivery.started());
}

#[tokio::test]
async fn an_ended_chat_run_is_taken_up_only_while_its_host_says_it_is_ending() {
    let (slot, host) = ready_slot();
    host.set_standing("chat-done", RunStanding::Ended);
    host.set_standing("chat-ending", RunStanding::Ending);
    let delivery = Delivery::start(Some(slot)).await;
    delivery.chat_run("chat-done", 9005, true).await;
    delivery.chat_run("chat-ending", 9006, true).await;

    delivery.deliver("decision-ending").await.unwrap();

    assert_eq!(host.ended(), ["chat-ending"]);
    assert!(delivery.started());
}

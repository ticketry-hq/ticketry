//! Replacement ends a Work Item's live runs on both hosts before the next
//! agent starts: a chat incumbent is ended and its host must confirm its T3
//! work stopped; one that does not confirm, or whose host is down or absent,
//! settles `previous_run_unconfirmed` and nothing starts.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use sea_orm::{ConnectionTrait, DatabaseConnection};
use ticketry_agent_execution::execute_launch_delivery as execute;
use ticketry_launch::{ChatHostSlot, RunStanding};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, LaunchPolicyDecision};

use super::chat_host_fake::{down_slot, ready_slot};
use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD;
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
                 issue_id,agent,host) VALUES ('{run}',{seq},'running','2026-12-08T09:00:00Z',\
                 {ended_at},'/tmp','task','{issue}','claude','t3_thread')"
            ))
            .await
            .unwrap();
    }

    async fn deliver(
        &self,
        decision_id: &str,
    ) -> Result<ticketry_entities::session::Model, String> {
        let decision = LaunchPolicyDecision {
            decision_id: decision_id.to_owned(),
            idempotency_key: format!("key-{decision_id}"),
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

    let session = delivery.deliver("decision-chat-1").await.unwrap();

    assert!(session.terminated_at.is_none());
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
async fn a_chat_host_that_is_down_or_absent_leaves_the_incumbent_unconfirmed() {
    let (slot, _host) = down_slot();
    let down = Delivery::start(Some(slot)).await;
    down.chat_run("chat-down", 9003, false).await;
    assert_eq!(
        down.deliver("decision-down").await.unwrap_err(),
        "previous_run_unconfirmed"
    );
    assert!(!down.started());

    let absent = Delivery::start(None).await;
    absent.chat_run("chat-absent", 9004, false).await;
    assert_eq!(
        absent.deliver("decision-absent").await.unwrap_err(),
        "previous_run_unconfirmed"
    );
    assert!(!absent.started());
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

//! Phase 3 acceptance on the delivery path every launch route shares (Run
//! item, Run now, auto-start), with a fake chat host (LLD D-24). Each case
//! proves the next agent starts only after the previous run's end is
//! confirmed. The same cases run live against the pinned t3 in the root
//! package's opt-in `ticket_chat_acceptance_live`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection};
use ticketry_runs::RunHostKind;
use ticketry_terminal::{CleanupKillResult, CleanupRuntimeObservation, TerminalCleanupRuntime};
use ticketry_work_management::{record, LaunchPolicyDecision};

use super::chat_delivery::{ChatDelivery, INCUMBENT};
use super::chat_host_fake::{down_slot, ready_slot, FakeChatRunHost};
use super::launch_delivery::execution_legacy_fixture::{CLAIMED_CHILD, MODULE, PROJECT};
use super::launch_delivery::{count, decision};

/// A terminal agent that runs until its verified kill. The kill records
/// what had happened by then: how many chat starts, and how many destination
/// effects were prepared and not yet applied.
struct KillWitness {
    host: Arc<FakeChatRunHost>,
    database: Mutex<Option<DatabaseConnection>>,
    killed: AtomicBool,
    kills: Mutex<Vec<(usize, i64)>>,
}

impl KillWitness {
    fn new(host: &Arc<FakeChatRunHost>) -> Arc<Self> {
        Arc::new(Self {
            host: host.clone(),
            database: Mutex::new(None),
            killed: AtomicBool::new(false),
            kills: Mutex::new(Vec::new()),
        })
    }

    fn watch(&self, database: &DatabaseConnection) {
        *self.database.lock().unwrap() = Some(database.clone());
    }

    fn kills(&self) -> Vec<(usize, i64)> {
        self.kills.lock().unwrap().clone()
    }
}

#[async_trait]
impl TerminalCleanupRuntime for KillWitness {
    async fn inspect(
        &self,
        _terminal: &ticketry_entities::session::Model,
    ) -> CleanupRuntimeObservation {
        if self.killed.load(Ordering::SeqCst) {
            CleanupRuntimeObservation::Missing
        } else {
            CleanupRuntimeObservation::Running
        }
    }

    async fn kill_verified(
        &self,
        _terminal: &ticketry_entities::session::Model,
    ) -> CleanupKillResult {
        let database = self.database.lock().unwrap().clone().expect("watched");
        let prepared = count(
            &database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects \
             WHERE state IN ('prepared', 'leased')",
        )
        .await;
        self.kills
            .lock()
            .unwrap()
            .push((self.host.started().len(), prepared));
        self.killed.store(true, Ordering::SeqCst);
        CleanupKillResult::Killed
    }
}

/// A workflow replacement for the task on `host`.
async fn press(chat: &ChatDelivery, id: &str, host: &str) -> LaunchPolicyDecision {
    record(
        &chat.database,
        &LaunchPolicyDecision {
            chat_environment_id: None,
            decision_id: id.to_owned(),
            idempotency_key: format!("key-{id}"),
            host: Some(host.to_owned()),
            caller_scope: ticketry_work_management::CallerScope::Subtree,
            ..decision()
        },
    )
    .await
    .unwrap()
}

/// A live terminal agent on the task, with its open session.
async fn terminal_incumbent(chat: &ChatDelivery) -> String {
    let run = uuid::Uuid::new_v4().to_string();
    let name = ticketry_terminal::PersistedSessionName::for_agent_run(&run)
        .unwrap()
        .into_string();
    chat.database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, cwd, workflow_chat) \
             VALUES ('{run}', '{CLAIMED_CHILD}', 'claude', 'running', \
             '2026-12-08 09:00:00', 'task', '/tmp', 1); \
             INSERT INTO agent_terminal_sessions (agent_run_id, tmux_session_name, task_id, \
             module_id, project_id, created_at, scope, agent) VALUES ('{run}', '{name}', \
             '{CLAIMED_CHILD}', '{MODULE}', '{PROJECT}', '2026-12-08 09:00:00', 'task', 'claude');"
        ))
        .await
        .unwrap();
    run
}

async fn session_open(chat: &ChatDelivery, run: &str) -> bool {
    count(
        &chat.database,
        &format!(
            "SELECT COUNT(*) AS count FROM agent_terminal_sessions WHERE agent_run_id = '{run}' \
             AND terminated_at IS NULL AND runtime_cleanup_pending = 0"
        ),
    )
    .await
        == 1
}

async fn rows(chat: &ChatDelivery, table: &str) -> i64 {
    count(
        &chat.database,
        &format!("SELECT COUNT(*) AS count FROM {table}"),
    )
    .await
}

/// [overhaul-926] Replacement from terminal to chat: the chat destination is
/// admitted and prepared first, then the terminal agent's verified kill
/// completes, then the chat run starts. A destination the host cannot take
/// leaves the terminal agent live.
#[tokio::test]
async fn replacement_terminal_to_chat() {
    let (slot, host) = down_slot();
    let witness = KillWitness::new(&host);
    let chat = ChatDelivery::with_cleanup((slot, host), witness.clone()).await;
    witness.watch(&chat.database);
    let terminal = terminal_incumbent(&chat).await;

    let refused = press(&chat, "decision-926-refused", "t3_thread").await;
    assert_eq!(
        chat.deliver(&refused).await,
        Err("chat_host_unavailable".to_owned())
    );
    assert!(witness.kills().is_empty(), "never killed");
    assert!(session_open(&chat, &terminal).await, "terminal agent live");
    assert!(!chat.ended(&terminal).await);
    assert_eq!(rows(&chat, "runs_launch_effects").await, 0);

    chat.host.ready.store(true, Ordering::SeqCst);
    let replacing = press(&chat, "decision-926", "t3_thread").await;
    let launched = chat.deliver(&replacing).await.unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(
        witness.kills(),
        [(0, 1)],
        "killed once, with the destination prepared and nothing started"
    );
    assert_eq!(chat.host.started().len(), 1, "then the chat run starts");
    assert_eq!(chat.host.started()[0].agent_run_id, launched.agent_run_id);
    assert!(chat.ended(&terminal).await);
    assert!(!session_open(&chat, &terminal).await);
    assert!(chat.delivered(&replacing).await);
}

/// [overhaul-927] Replacement from chat to terminal: the chat run's end is
/// recorded and its host confirms the thread stopped before the terminal
/// agent starts; a chat agent at work is replaced by one press, no Retry; one
/// whose cleanup does not confirm settles `previous_run_unconfirmed` and
/// starts nothing.
#[tokio::test]
async fn replacement_chat_to_terminal() {
    let chat = Arc::new(ChatDelivery::with(ready_slot()).await);
    chat.incumbent().await;
    let (entered, release) = chat.host.gate_next_end();
    let replacing = press(&chat, "decision-927", "terminal").await;

    let delivering = {
        let chat = chat.clone();
        let replacing = replacing.clone();
        tokio::spawn(async move { chat.deliver(&replacing).await })
    };
    tokio::time::timeout(Duration::from_secs(30), entered.notified())
        .await
        .expect("the delivery asks the host to end the chat run");
    assert!(chat.ended(INCUMBENT).await, "the end is recorded first");
    assert!(
        !chat.runtime.running.load(Ordering::SeqCst),
        "no terminal agent while the host is confirming"
    );
    release.notify_one();
    let launched = delivering.await.unwrap().unwrap();

    assert_eq!(launched.host, RunHostKind::Terminal);
    assert!(chat.runtime.running.load(Ordering::SeqCst));
    assert_eq!(chat.host.ended(), [INCUMBENT], "one end, no Retry");
    assert!(chat.host.started().is_empty());
    assert!(chat.delivered(&replacing).await);

    // A chat agent whose cleanup does not confirm holds the item.
    let held = ChatDelivery::with(ready_slot()).await;
    held.incumbent().await;
    held.host.hold(INCUMBENT);
    let refused = press(&held, "decision-927-held", "terminal").await;
    assert_eq!(
        held.deliver(&refused).await,
        Err("previous_run_unconfirmed".to_owned())
    );
    assert!(!held.runtime.running.load(Ordering::SeqCst));
    assert_eq!(
        count(
            &held.database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects \
             WHERE state = 'failed' AND last_error_code = 'previous_run_unconfirmed'",
        )
        .await,
        1,
        "the destination is settled, so recovery never starts it"
    );
    held.host.confirm(INCUMBENT);
    let pressed_again = press(&held, "decision-927-again", "terminal").await;
    held.deliver(&pressed_again).await.unwrap();
    assert!(held.runtime.running.load(Ordering::SeqCst));
}

/// [overhaul-928] A retry after a chat host outage, in D-28's order: while
/// the host is down the retry is refused `chat_host_unavailable` with nothing
/// written, and can be pressed again; once the host is back but the previous
/// run's cleanup is pending it is refused `previous_run_unconfirmed`; after
/// the cleanup confirms the next run starts on Chat. The host fake confirms
/// when told to; that the real chat host confirms after its sidecar restarts
/// is `ticketry-chat-host`'s `run_cleanup_restart_tests`.
#[tokio::test]
async fn serial_retry_after_host_outage() {
    const PREVIOUS: &str = "chat-before-outage";
    let chat = ChatDelivery::with(down_slot()).await;
    chat.database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id,ticket_seq,status,started_at,ended_at,cwd,scope,\
             issue_id,agent,host,workflow_chat) VALUES ('{PREVIOUS}',9280,'failed','2026-12-08T09:00:00Z',\
             '2026-12-08T09:30:00Z','/tmp','task','{CLAIMED_CHILD}','claude','t3_thread',1)"
        ))
        .await
        .unwrap();
    chat.host.hold(PREVIOUS);
    let runs = rows(&chat, "agent_runs").await;

    for id in ["decision-928-down-1", "decision-928-down-2"] {
        let retry = press(&chat, id, "t3_thread").await;
        assert_eq!(
            chat.deliver(&retry).await,
            Err("chat_host_unavailable".to_owned()),
            "{id}"
        );
        assert!(chat.host.ended().is_empty(), "{id}: host never asked");
        assert_eq!(rows(&chat, "runs_launch_effects").await, 0, "{id}");
        assert_eq!(rows(&chat, "agent_runs").await, runs, "{id}: no run");
    }

    chat.host.ready.store(true, Ordering::SeqCst);
    let pending = press(&chat, "decision-928-pending", "t3_thread").await;
    assert_eq!(
        chat.deliver(&pending).await,
        Err("previous_run_unconfirmed".to_owned())
    );
    assert_eq!(chat.host.ended(), [PREVIOUS]);
    assert!(chat.host.started().is_empty());

    chat.host.confirm(PREVIOUS);
    let confirmed = press(&chat, "decision-928-confirmed", "t3_thread").await;
    let launched = chat.deliver(&confirmed).await.unwrap();
    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(chat.host.started().len(), 1);
    assert_eq!(chat.host.started()[0].agent_run_id, launched.agent_run_id);
}

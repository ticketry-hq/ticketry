//! Run item into the ticket's running chat (CDN-3634): a Run press with a
//! live chat in the state's folder sends the state's prompt into that chat
//! as a follow-up, or sends nothing when the chat already had that prompt
//! since the ticket's latest move. Neither ends the chat. Run in terminal,
//! a chat in another folder and no live chat take the launch path as before.

use std::sync::Arc;

use sea_orm::{ConnectionTrait, EntityTrait, PaginatorTrait};
use std::sync::atomic::Ordering;
use ticketry_agent_execution::{launch_run_item, RunItemDelivery, RunItemLaunch};
use ticketry_entities::launch_policy_decision;

use ticketry_launch::{ChatHostSlot, Delivery, RunHostError};
use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};

use super::chat_host_fake::{ready_slot, FakeChatRunHost};
use super::launch_delivery::SettlingCleanupRuntime;
use super::launch_delivery_routing::StartingRuntime;
use super::run_now_chat_preflight::worktree_index;
use super::run_now_fixture::{fixture_with_chat_host, human, link_module, Fixture, TASK};

const CHAT_RUN: &str = "chat-running";

struct Press {
    fixture: Fixture,
    folder: tempfile::TempDir,
    host: Arc<FakeChatRunHost>,
    launch: TerminalLaunchService,
    cleanup: TerminalCleanupService,
}

impl Press {
    /// The Story moved into Implement by Run Now, its module linked to a
    /// folder, and a Ready chat host installed. No chat run yet.
    async fn start() -> Self {
        let fixture = fixture_with_chat_host(None, ChatHostSlot::new()).await;
        worktree_index(&fixture).await;
        let folder = tempfile::tempdir().unwrap();
        link_module(&fixture.database, &folder.path().display().to_string()).await;
        fixture.service.execute(human(TASK)).await.unwrap();
        ticketry_runs::install_chat_journal_schema(&fixture.database)
            .await
            .unwrap();
        let (slot, host) = ready_slot();
        let launch = TerminalLaunchService::new(
            fixture.database.clone(),
            Arc::new(StartingRuntime::default()),
        )
        .with_chat_host(slot);
        let cleanup =
            TerminalCleanupService::new(fixture.database.clone(), Arc::new(SettlingCleanupRuntime));
        Self {
            fixture,
            folder,
            host,
            launch,
            cleanup,
        }
    }

    /// As [`Self::start`], with a running chat in the module folder.
    async fn with_chat() -> Self {
        let press = Self::start().await;
        let folder = press.folder.path().display().to_string();
        press.chat_in(&folder).await;
        press
    }

    async fn chat_in(&self, folder: &str) {
        self.fixture
            .database
            .execute_unprepared(&format!(
                "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, \
                 cwd, host) VALUES ('{CHAT_RUN}', '{TASK}', 'claude', 'running', \
                 CURRENT_TIMESTAMP, 'task', '{folder}', 't3_thread')"
            ))
            .await
            .unwrap();
    }

    async fn run(&self, host: Option<RunHostKind>) -> Result<RunItemLaunch, String> {
        launch_run_item(
            &self.fixture.database,
            &self.launch,
            &self.cleanup,
            TASK.to_owned(),
            host,
        )
        .await
    }

    /// The texts the chat was sent as follow-ups, in order.
    fn sent(&self) -> Vec<String> {
        self.host
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .map(|(run, text, _)| {
                assert_eq!(run, CHAT_RUN);
                text.clone()
            })
            .collect()
    }

    /// The state's prompt, as a Run press composes it: sent once into the
    /// chat and then forgotten, since the fake host journals nothing.
    async fn prompt(&self) -> String {
        self.host.answer([Ok(Delivery::Sent)]);
        self.run(None).await.unwrap();
        let prompt = self.sent().pop().unwrap();
        self.host.deliveries.lock().unwrap().clear();
        prompt
    }

    /// A message the chat journal holds for the chat, as the real host
    /// writes it.
    async fn journaled(&self, text: &str, created_at: &str, launch_step: i64) {
        let payload = serde_json::json!({ "type": "message.dispatch", "text": text }).to_string();
        self.fixture
            .database
            .execute_unprepared(&format!(
                "INSERT INTO t3_thread_commands (command_id, agent_run_id, kind, thread_id, \
                 payload_digest, payload, state, created_at, launch_step) VALUES \
                 ('command-{created_at}', '{CHAT_RUN}', 'dispatch_message', 'thread-1', \
                 'digest', '{}', 'accepted', '{created_at}', {launch_step})",
                payload.replace('\'', "''")
            ))
            .await
            .unwrap();
    }

    async fn decisions(&self) -> u64 {
        launch_policy_decision::Entity::find()
            .count(&self.fixture.database)
            .await
            .unwrap()
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[tokio::test]
async fn a_run_with_a_live_chat_sends_the_states_prompt_into_it() {
    let press = Press::with_chat().await;
    press.host.answer([Ok(Delivery::Sent)]);

    let launched = press.run(None).await.unwrap();

    assert_eq!(launched.delivery, RunItemDelivery::SentToChat);
    assert_eq!(launched.run.agent_run_id, CHAT_RUN);
    assert_eq!(launched.run.host, RunHostKind::T3Thread);
    let sent = press.sent();
    assert_eq!(sent.len(), 1, "one follow-up");
    assert!(
        sent[0].contains("Implement this task."),
        "the state's prompt: {}",
        sent[0]
    );
    assert!(press.host.started().is_empty(), "no new chat");
    assert!(press.host.ended().is_empty(), "the chat keeps running");
}

#[tokio::test]
async fn a_second_run_after_the_follow_up_sends_nothing() {
    let press = Press::with_chat().await;
    let prompt = press.prompt().await;
    // The real host journals the follow-up it sent.
    press.journaled(&prompt, &now(), 0).await;
    let recorded = press.decisions().await;

    let launched = press.run(None).await.unwrap();

    assert_eq!(launched.delivery, RunItemDelivery::AlreadySent);
    assert_eq!(launched.run.agent_run_id, CHAT_RUN);
    assert!(press.sent().is_empty(), "nothing sent");
    assert_eq!(press.decisions().await, recorded, "nothing recorded");
    assert!(press.host.ended().is_empty() && press.host.started().is_empty());
}

#[tokio::test]
async fn a_chat_started_in_this_state_already_had_the_prompt() {
    let press = Press::with_chat().await;
    let prompt = press.prompt().await;
    // A launch's first message: the run-tools preamble, then the prompt.
    press
        .journaled(&format!("Use the run tools.\n\n{prompt}"), &now(), 2)
        .await;

    let launched = press.run(None).await.unwrap();

    assert_eq!(launched.delivery, RunItemDelivery::AlreadySent);
    assert!(press.sent().is_empty());
}

#[tokio::test]
async fn a_prompt_sent_before_the_latest_move_is_sent_again() {
    let press = Press::with_chat().await;
    let prompt = press.prompt().await;
    press
        .journaled(&prompt, "2020-01-01T00:00:00.000Z", 0)
        .await;
    press.host.answer([Ok(Delivery::Sent)]);

    let launched = press.run(None).await.unwrap();

    assert_eq!(launched.delivery, RunItemDelivery::SentToChat);
    assert_eq!(press.sent(), [prompt]);
}

/// The press took the launch path a press with no running chat takes: its
/// decision was recorded and handed to terminal launch delivery, which this
/// store (no terminal storage) refuses at its first write. Replacing a live
/// run on that path is covered by the launch delivery suites.
async fn took_the_launch_path(
    press: &Press,
    launched: Result<RunItemLaunch, String>,
    recorded: u64,
) {
    assert_eq!(launched, Err("terminal_launch_storage_failed".to_owned()));
    assert_eq!(press.decisions().await, recorded + 1, "a launch decision");
    assert!(press.sent().is_empty(), "nothing sent into the chat");
}

#[tokio::test]
async fn run_in_terminal_still_takes_the_launch_path() {
    let press = Press::with_chat().await;
    let recorded = press.decisions().await;

    let launched = press.run(Some(RunHostKind::Terminal)).await;

    took_the_launch_path(&press, launched, recorded).await;
}

#[tokio::test]
async fn a_chat_in_another_folder_takes_the_launch_path() {
    let press = Press::start().await;
    let elsewhere = tempfile::tempdir().unwrap();
    press.chat_in(&elsewhere.path().display().to_string()).await;
    let recorded = press.decisions().await;

    let launched = press.run(None).await;

    took_the_launch_path(&press, launched, recorded).await;
}

#[tokio::test]
async fn with_no_live_chat_a_run_takes_the_launch_path() {
    let press = Press::start().await;
    let recorded = press.decisions().await;

    let launched = press.run(None).await;

    took_the_launch_path(&press, launched, recorded).await;
}

#[tokio::test]
async fn a_chat_host_that_is_down_refuses_the_press_before_anything_is_recorded() {
    let press = Press::with_chat().await;
    press.host.ready.store(false, Ordering::SeqCst);
    let recorded = press.decisions().await;

    let launched = press.run(None).await;

    assert_eq!(launched, Err("chat_host_unavailable".to_owned()));
    assert_eq!(press.decisions().await, recorded, "no decision spent");
    assert!(press.sent().is_empty());
    assert!(press.host.ended().is_empty(), "the chat keeps running");
}

#[tokio::test]
async fn a_follow_up_the_host_cannot_take_is_a_stable_code_and_keeps_the_chat() {
    for (answer, code) in [
        (Ok(Delivery::Rejected), "chat_follow_up_rejected"),
        (
            Err(RunHostError::Rejected {
                message: "thread is closed".to_owned(),
            }),
            "chat_follow_up_rejected",
        ),
        (Err(RunHostError::Unavailable), "chat_host_unavailable"),
    ] {
        let press = Press::with_chat().await;
        press.host.answer([answer]);

        let launched = press.run(None).await;

        assert_eq!(launched, Err(code.to_owned()));
        assert!(press.host.started().is_empty(), "no new chat");
        assert!(press.host.ended().is_empty(), "the chat keeps running");
    }
}

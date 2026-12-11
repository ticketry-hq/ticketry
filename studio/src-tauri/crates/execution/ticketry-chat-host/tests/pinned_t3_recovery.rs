//! Opt-in acceptance [overhaul-923]: Chat Conversation launch recovery
//! against the real pinned `t3@0.1.14`, on Claude and on Codex. CI never runs
//! it.
//!
//! ```text
//! TICKETRY_T3_LIVE_EXECUTABLE=<guarded wrapper> TICKETRY_T3_LIVE_BINARY=<the t3 it runs> \
//! TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> TICKETRY_T3_LIVE_PORT=<port> \
//!   cargo test -p ticketry-chat-host --features test-checkpoints \
//!     --test pinned_t3_recovery -- --ignored --nocapture --test-threads=1 claude_
//! ```
//!
//! (then `codex_` the same way). The cases share one sidecar, so they run one
//! at a time. Each case gives one run, one thread, one first prompt and no
//! continuation run:
//!
//! - **Lost reply:** the after-reply checkpoint drops T3's `launchThread`
//!   answer while T3 stays up. A second host over the same store waits for
//!   turn 1 and recovers: the thread holds the message, so the launch is
//!   adopted with no second `launchThread`.
//! - **SIGKILL between accept and settle:** the checkpoint kills the sidecar
//!   after T3 accepted the launch and before Ticketry recorded it. The
//!   supervisor brings a new sidecar up and recovery adopts the launch.
//!   The test kills only the process listening on the configured port, and
//!   only when its executable is `TICKETRY_T3_LIVE_BINARY`.
//! - **Follow-up after a crash:** a follow-up journaled and never sent (as a
//!   crash right after the journal write leaves it) is resent once with its
//!   saved command id; its answer lost after that, it is adopted, not sent
//!   again.
//!
//! The sidecar is left running; stop it by hand.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use ticketry_chat_host::{
    AfterReplyCheckpoint, ChatHostConfig, ChatHostStatus, ChatHostSupervisor, ChatLaunchRecovery,
    ChatRunHost,
};
use ticketry_launch::{ChatStartRequest, RunHost, RunHostError};
use ticketry_runs::{
    LaunchEffectRecord, LaunchIntent, LaunchPreparationParticipant, PrepareLaunchRequest,
    RunHostKind, RunSnapshot, RunsPersistenceError, RunsServices,
};

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

const PROMPT: &str = "reply with the word ok";
const FOLLOW_UP: &str = "reply with the word again";
const LEASE_OWNER: &str = "live-owner";
/// Every status a finished T3 run can hold.
const FINISHED: &[&str] = &["completed", "failed", "interrupted", "cancelled"];

struct Live {
    config: ChatHostConfig,
    /// The real `t3` behind the wrapper: the only process the SIGKILL case kills.
    binary: Option<PathBuf>,
    port: u16,
}

fn live() -> Option<Live> {
    let executable = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_EXECUTABLE")?);
    let data_dir = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_DATA_DIR")?);
    let port: u16 = std::env::var("TICKETRY_T3_LIVE_PORT").ok()?.parse().ok()?;
    assert!(
        !data_dir.to_string_lossy().contains("/.t3"),
        "never point the live test at a real T3 home"
    );
    Some(Live {
        config: ChatHostConfig::new(executable, port, &data_dir).unwrap(),
        binary: std::env::var_os("TICKETRY_T3_LIVE_BINARY").map(PathBuf::from),
        port,
    })
}

async fn store() -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = fixture::open().await;
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE terminal_launch_material (
                effect_id TEXT PRIMARY KEY, agent_run_id TEXT NOT NULL,
                schema_version INTEGER NOT NULL, request_id TEXT NOT NULL,
                issue_id TEXT NOT NULL, project_id TEXT NOT NULL, module_id TEXT NOT NULL,
                task_id TEXT NOT NULL, provider TEXT, profile TEXT, model TEXT, reasoning TEXT,
                scope TEXT NOT NULL, doc_rel_path TEXT, prompt TEXT,
                resume_from_agent_run_id TEXT, required_skills TEXT NOT NULL DEFAULT '[]',
                working_directory_identity TEXT NOT NULL, design_directory_identity TEXT,
                initial_columns INTEGER NOT NULL, initial_rows INTEGER NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                host TEXT NOT NULL DEFAULT 'terminal'
            )",
        )
        .await
        .unwrap();
    (directory, database)
}

/// The launch material row the terminal preparation writes, then the host's
/// own participant, in the same transaction.
struct WithMaterial<'a> {
    host: &'a ChatRunHost,
    provider: &'static str,
}

#[async_trait]
impl LaunchPreparationParticipant for WithMaterial<'_> {
    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO terminal_launch_material
                 (effect_id, agent_run_id, schema_version, request_id, issue_id, project_id,
                  module_id, task_id, provider, prompt, scope, working_directory_identity,
                  initial_columns, initial_rows, host)
                 VALUES (?, ?, 1, ?, ?, ?, ?, ?, ?, ?, 'instant', 'module:live', 80, 24,
                         't3_thread')",
                vec![
                    intent.effect_id.clone().into(),
                    intent.agent_run_id.clone().into(),
                    intent.request_id.clone().into(),
                    fixture::MODULE.into(),
                    fixture::PROJECT.into(),
                    fixture::MODULE.into(),
                    fixture::MODULE.into(),
                    self.provider.into(),
                    PROMPT.into(),
                ],
            ))
            .await
            .map_err(|error| {
                RunsPersistenceError::new(
                    ticketry_runs::RunsPersistenceErrorCode::Storage,
                    error.to_string(),
                )
            })?;
        self.host
            .preparation_participant()
            .unwrap()
            .prepare_in(transaction, intent, reused)
            .await
    }
}

async fn text(database: &DatabaseConnection, sql: &str) -> Option<String> {
    database
        .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
        .await
        .unwrap()
        .and_then(|row| {
            row.try_get_by_index::<String>(0)
                .ok()
                .or_else(|| row.try_get_by_index::<i64>(0).ok().map(|n| n.to_string()))
        })
}

/// One live round: a scratch store, a worktree folder and a Ready supervisor.
struct Round {
    _store: tempfile::TempDir,
    database: DatabaseConnection,
    _folder: tempfile::TempDir,
    folder: String,
    supervisor: Arc<ChatHostSupervisor>,
    provider: &'static str,
}

impl Round {
    async fn start(live: &Live, provider: &'static str) -> Self {
        let (store, database) = store().await;
        let folder = tempfile::tempdir().unwrap();
        let folder_text = folder
            .path()
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let supervisor =
            ChatHostSupervisor::start(live.config.clone().with_run_store(database.clone()));
        let round = Self {
            _store: store,
            database,
            _folder: folder,
            folder: folder_text,
            supervisor,
            provider,
        };
        round.wait_ready(Duration::from_secs(90)).await;
        round
    }

    async fn wait_ready(&self, limit: Duration) {
        let mut status = self.supervisor.subscribe_status();
        tokio::time::timeout(limit, status.wait_for(|s| *s == ChatHostStatus::Ready))
            .await
            .expect("the chat host became Ready")
            .unwrap();
    }

    fn host(&self) -> Arc<ChatRunHost> {
        ChatRunHost::new(self.supervisor.clone(), self.database.clone(), None)
    }

    /// Prepares and claims a Chat Conversation launch, as the terminal
    /// launch path does before it calls the host.
    async fn prepare(&self, host: &ChatRunHost) -> LaunchEffectRecord {
        let seed = uuid::Uuid::new_v4().simple().to_string();
        let prepared = RunsServices::new(self.database.clone())
            .effects()
            .prepare_launch_with(
                PrepareLaunchRequest {
                    intent: LaunchIntent {
                        chat_environment_id: None,
                        effect_id: uuid::Uuid::new_v4().simple().to_string(),
                        agent_run_id: format!("live-{seed}"),
                        automation_attempt_id: None,
                        request_id: format!("live-request-{seed}"),
                        project_id: fixture::PROJECT.to_owned(),
                        issue_id: fixture::MODULE.to_owned(),
                        scope: "instant".to_owned(),
                        provider: Some(self.provider.to_owned()),
                        target_kind: "module".to_owned(),
                        target_id: fixture::MODULE.to_owned(),
                        policy_reference: None,
                        host: RunHostKind::T3Thread,
                    },
                    snapshot: RunSnapshot {
                        cwd: Some(self.folder.clone()),
                        initial_prompt: Some(PROMPT.to_owned()),
                        ..RunSnapshot::default()
                    },
                },
                &WithMaterial {
                    host,
                    provider: self.provider,
                },
            )
            .await
            .unwrap();
        let effect = prepared.effect;
        RunsServices::new(self.database.clone())
            .effects()
            .claim(&effect.effect_id, LEASE_OWNER, 120)
            .await
            .unwrap();
        effect
    }

    async fn launch(
        &self,
        host: &ChatRunHost,
        effect: &LaunchEffectRecord,
    ) -> Result<(), RunHostError> {
        host.start(ChatStartRequest {
            agent_run_id: effect.agent_run_id.clone(),
            effect_id: effect.effect_id.clone(),
            lease_owner: LEASE_OWNER.into(),
            project_id: fixture::PROJECT.into(),
            worktree_path: self.folder.clone(),
            provider: self.provider.into(),
            model: None,
            prompt: PROMPT.into(),
            ticket: None,
        })
        .await
    }

    /// Waits until the thread holds `runs` T3 runs and the last one has
    /// finished; returns their statuses.
    async fn wait_runs_finished(&self, host: &ChatRunHost, run: &str, runs: usize) -> Vec<String> {
        let mut last = Vec::new();
        for _ in 0..90 {
            if let Some(statuses) = host.t3_run_statuses(run).await {
                let finished = statuses.len() >= runs
                    && statuses
                        .last()
                        .is_some_and(|status| FINISHED.contains(&status.as_str()));
                last = statuses;
                if finished {
                    return last;
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        panic!("T3 run {runs} did not finish within three minutes: {last:?}");
    }

    /// Expires the launch lease, as a restarted Ticketry finds it, and runs
    /// one recovery pass on a fresh host.
    async fn recover(&self) -> Arc<ChatRunHost> {
        self.database
            .execute_unprepared(
                "UPDATE runs_launch_effects SET lease_expires_at = '2000-01-01 00:00:00'
                 WHERE state = 'leased'",
            )
            .await
            .unwrap();
        let host = self.host();
        ChatLaunchRecovery::new(host.clone()).reconcile().await;
        host
    }

    async fn count(&self, sql: &str) -> String {
        text(&self.database, sql).await.unwrap_or_default()
    }

    /// One run with one thread, a launch applied once and no continuation run.
    async fn assert_one_run(&self, effect: &LaunchEffectRecord, adopted: bool) {
        let run = &effect.agent_run_id;
        assert_eq!(
            self.count("SELECT COUNT(*) FROM agent_runs").await,
            "1",
            "one run and no continuation run"
        );
        assert_eq!(
            self.count("SELECT COUNT(*) FROM agent_runs WHERE resumed_from IS NOT NULL")
                .await,
            "0"
        );
        let thread = self
            .count(&format!(
                "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
            ))
            .await;
        assert!(!thread.is_empty(), "the run has its thread");
        let shape: String = thread
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { 'x' } else { c })
            .collect();
        eprintln!("[{}] thread id shape: {shape}", self.provider);
        assert_eq!(
            self.count(&format!(
                "SELECT state FROM runs_launch_effects WHERE effect_id = '{}'",
                effect.effect_id
            ))
            .await,
            "applied"
        );
        assert_eq!(
            self.count(
                "SELECT COUNT(*) || ':' || MIN(state) || ':' || COUNT(DISTINCT thread_id)
                 FROM t3_thread_commands WHERE kind = 'launch_thread'"
            )
            .await,
            "1:accepted:1",
            "one launchThread, accepted, on one thread"
        );
        if adopted {
            assert!(
                self.count("SELECT runtime_evidence FROM runs_launch_effects")
                    .await
                    .contains("\"adopted\":true")
            );
        }
    }
}

/// A checkpoint that drops the first `launchThread` answer and then lets
/// every later one through; `before_drop` runs once, just before the drop.
fn drop_first_reply(
    before_drop: impl Fn() + Send + Sync + 'static,
) -> (AfterReplyCheckpoint, Arc<AtomicBool>) {
    let dropped = Arc::new(AtomicBool::new(false));
    let flag = dropped.clone();
    let checkpoint: AfterReplyCheckpoint = Arc::new(move || {
        if flag.swap(true, Ordering::SeqCst) {
            return false;
        }
        before_drop();
        true
    });
    (checkpoint, dropped)
}

/// The pid listening on `port`, if its executable is `binary`.
fn verified_listener(port: u16, binary: &Path) -> Result<u32, String> {
    let listing = std::process::Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-t"])
        .output()
        .map_err(|error| format!("lsof: {error}"))?;
    let pids: Vec<u32> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect();
    let [pid] = pids.as_slice() else {
        return Err(format!("expected one listener on {port}, found {pids:?}"));
    };
    let command = std::process::Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output()
        .map_err(|error| format!("ps: {error}"))?;
    let executable = PathBuf::from(String::from_utf8_lossy(&command.stdout).trim());
    let expected = binary.canonicalize().map_err(|error| format!("{error}"))?;
    if executable.canonicalize().ok().as_deref() != Some(expected.as_path()) {
        return Err(format!(
            "the listener on {port} is {}, not the scratch t3",
            executable.display()
        ));
    }
    Ok(*pid)
}

async fn lost_reply_is_adopted(provider: &'static str) {
    let Some(live) = live() else {
        eprintln!("TICKETRY_T3_LIVE_* not set; skipped");
        return;
    };
    let round = Round::start(&live, provider).await;
    let first = round.host();
    let (checkpoint, dropped) = drop_first_reply(|| {});
    first.set_after_reply_checkpoint(Some(checkpoint));
    let effect = round.prepare(&first).await;
    let started = round.launch(&first, &effect).await;
    assert!(
        matches!(started, Err(RunHostError::Pending { .. })),
        "{started:?}"
    );
    assert!(dropped.load(Ordering::SeqCst), "the checkpoint ran");
    drop(first);

    // A restarted host waits for turn 1 to finish, then recovers.
    let waiting = round.host();
    let statuses = round
        .wait_runs_finished(&waiting, &effect.agent_run_id, 1)
        .await;
    eprintln!("[{provider}] turn 1 before recovery: {statuses:?}");
    let recovered = round.recover().await;

    round.assert_one_run(&effect, true).await;
    let statuses = recovered
        .t3_run_statuses(&effect.agent_run_id)
        .await
        .unwrap();
    // The turn's outcome is the provider's (a signed-out scratch home fails
    // it); recovery is judged on the count: one first prompt, never re-sent.
    assert_eq!(statuses.len(), 1, "one first prompt: {statuses:?}");
    assert!(FINISHED.contains(&statuses[0].as_str()), "{statuses:?}");
    round.supervisor.shutdown().await;
}

async fn sigkill_between_accept_and_settle_is_adopted(provider: &'static str) {
    let Some(live) = live() else {
        eprintln!("TICKETRY_T3_LIVE_* not set; skipped");
        return;
    };
    let Some(binary) = live.binary.clone() else {
        eprintln!("TICKETRY_T3_LIVE_BINARY not set; the SIGKILL case is skipped");
        return;
    };
    let round = Round::start(&live, provider).await;
    let victim = verified_listener(live.port, &binary).expect("the sidecar to kill");
    let first = round.host();
    let port = live.port;
    let (checkpoint, dropped) = drop_first_reply(move || {
        // Check again at the moment of the kill: the same process, still ours.
        let pid = verified_listener(port, &binary).expect("the sidecar to kill");
        assert_eq!(pid, victim, "the sidecar changed under the test");
        let killed = std::process::Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status()
            .expect("kill");
        assert!(killed.success(), "SIGKILL {pid}");
        eprintln!("SIGKILL sent to the sidecar after T3 accepted the launch");
    });
    first.set_after_reply_checkpoint(Some(checkpoint));
    let mut status = round.supervisor.subscribe_status();
    let effect = round.prepare(&first).await;
    let started = round.launch(&first, &effect).await;
    assert!(
        matches!(started, Err(RunHostError::Pending { .. })),
        "{started:?}"
    );
    assert!(dropped.load(Ordering::SeqCst), "the checkpoint ran");
    drop(first);

    // The supervisor notices the dead sidecar and brings a new one up.
    tokio::time::timeout(
        Duration::from_secs(60),
        status.wait_for(|s| *s != ChatHostStatus::Ready),
    )
    .await
    .expect("the host noticed the dead sidecar")
    .unwrap();
    round.wait_ready(Duration::from_secs(120)).await;
    let replacement =
        verified_listener(live.port, live.binary.as_deref().unwrap()).expect("a new sidecar");
    assert_ne!(replacement, victim, "a new sidecar answers");

    let recovered = round.recover().await;
    round.assert_one_run(&effect, true).await;
    let statuses = recovered
        .t3_run_statuses(&effect.agent_run_id)
        .await
        .unwrap();
    eprintln!("[{provider}] T3 runs after the restart: {statuses:?}");
    assert_eq!(
        statuses.len(),
        1,
        "one first prompt, never re-sent: {statuses:?}"
    );

    // A second pass changes nothing.
    let again = round.recover().await;
    round.assert_one_run(&effect, true).await;
    assert_eq!(
        again
            .t3_run_statuses(&effect.agent_run_id)
            .await
            .unwrap()
            .len(),
        1
    );
    round.supervisor.shutdown().await;
}

async fn follow_up_is_resent_once_after_a_crash(provider: &'static str) {
    let Some(live) = live() else {
        eprintln!("TICKETRY_T3_LIVE_* not set; skipped");
        return;
    };
    let round = Round::start(&live, provider).await;
    let first = round.host();
    let effect = round.prepare(&first).await;
    round
        .launch(&first, &effect)
        .await
        .expect("the launch settles");
    let run = effect.agent_run_id.clone();
    let statuses = round.wait_runs_finished(&first, &run, 1).await;
    eprintln!("[{provider}] turn 1: {statuses:?}");
    assert_eq!(statuses.len(), 1, "turn 1: {statuses:?}");
    drop(first);

    // A follow-up journaled with its payload, then Ticketry crashed before
    // sending it: the journal row is all that is left.
    let thread = round
        .count(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await;
    let command_id = format!("ticketry-message-command-{}", uuid::Uuid::new_v4());
    let message_id = format!("ticketry-message-{}", uuid::Uuid::new_v4());
    let payload = serde_json::json!({
        "commandId": command_id,
        "type": "message.dispatch",
        "createdBy": "user",
        "creationSource": "server",
        "threadId": thread,
        "attachments": [],
        "messageId": message_id,
        "text": FOLLOW_UP,
        "dispatchMode": {"type": "start_immediately"},
    })
    .to_string();
    round
        .database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO t3_thread_commands
             (command_id, agent_run_id, kind, thread_id, message_id, payload_digest, payload,
              state, created_at, launch_step)
             VALUES (?, ?, 'dispatch_message', ?, ?, 'pinned-follow-up', ?, 'pending',
                     CURRENT_TIMESTAMP, 0)",
            vec![
                command_id.clone().into(),
                run.clone().into(),
                thread.into(),
                message_id.into(),
                payload.into(),
            ],
        ))
        .await
        .unwrap();

    // Recovery after the restart resends it once, with its saved id.
    let recovered = round.recover().await;
    let follow_up_state =
        format!("SELECT state FROM t3_thread_commands WHERE command_id = '{command_id}'");
    assert_eq!(round.count(&follow_up_state).await, "accepted");
    let statuses = round.wait_runs_finished(&recovered, &run, 2).await;
    eprintln!("[{provider}] T3 runs after the resend: {statuses:?}");
    assert_eq!(statuses.len(), 2, "turn 1 and the follow-up: {statuses:?}");

    // The resend's answer lost as well: T3 holds the message, so the next
    // pass adopts it and sends nothing.
    round
        .database
        .execute_unprepared(&format!(
            "UPDATE t3_thread_commands SET state = 'pending', settled_at = NULL, sequence = NULL
             WHERE command_id = '{command_id}'"
        ))
        .await
        .unwrap();
    let again = round.recover().await;
    assert_eq!(round.count(&follow_up_state).await, "accepted");
    tokio::time::sleep(Duration::from_secs(5)).await;
    let statuses = again.t3_run_statuses(&run).await.unwrap();
    assert_eq!(
        statuses.len(),
        2,
        "the follow-up was not sent again: {statuses:?}"
    );
    round.assert_one_run(&effect, false).await;
    round.supervisor.shutdown().await;
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Claude sign-in; set TICKETRY_T3_LIVE_*"]
async fn claude_lost_launch_reply_is_adopted_without_a_second_send() {
    lost_reply_is_adopted("claude").await;
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Claude sign-in; set TICKETRY_T3_LIVE_*"]
async fn claude_sigkill_between_accept_and_settle_is_adopted_without_a_continuation() {
    sigkill_between_accept_and_settle_is_adopted("claude").await;
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Claude sign-in; set TICKETRY_T3_LIVE_*"]
async fn claude_follow_up_is_resent_once_after_a_crash() {
    follow_up_is_resent_once_after_a_crash("claude").await;
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Codex sign-in; set TICKETRY_T3_LIVE_*"]
async fn codex_lost_launch_reply_is_adopted_without_a_second_send() {
    lost_reply_is_adopted("codex").await;
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Codex sign-in; set TICKETRY_T3_LIVE_*"]
async fn codex_sigkill_between_accept_and_settle_is_adopted_without_a_continuation() {
    sigkill_between_accept_and_settle_is_adopted("codex").await;
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Codex sign-in; set TICKETRY_T3_LIVE_*"]
async fn codex_follow_up_is_resent_once_after_a_crash() {
    follow_up_is_resent_once_after_a_crash("codex").await;
}

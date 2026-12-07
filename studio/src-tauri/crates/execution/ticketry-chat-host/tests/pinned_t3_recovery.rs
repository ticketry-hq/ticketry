//! Opt-in: a lost `launchThread` reply is adopted, never re-sent, against the
//! real pinned `t3@0.1.14`. CI never runs it.
//!
//! ```text
//! TICKETRY_T3_LIVE_EXECUTABLE=<guarded wrapper> \
//! TICKETRY_T3_LIVE_DATA_DIR=<scratch data dir> TICKETRY_T3_LIVE_PORT=<port> \
//!   cargo test -p ticketry-chat-host --features test-checkpoints \
//!     --test pinned_t3_recovery -- --ignored --nocapture
//! ```
//!
//! The launch uses Claude with a trivial prompt. The after-reply checkpoint
//! drops T3's answer as a crash between the send and the record would. A
//! second host over the same store then waits for turn 1 to finish and runs
//! recovery once the lease has expired: the thread holds the message, so the
//! launch is adopted with no second `launchThread`. The sidecar is left
//! running; stop it by hand.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use ticketry_chat_host::{
    ChatHostConfig, ChatHostStatus, ChatHostSupervisor, ChatLaunchRecovery, ChatRunHost,
};
use ticketry_launch::{ChatStartRequest, RunHost, RunHostError};
use ticketry_runs::{
    LaunchIntent, LaunchPreparationParticipant, PrepareLaunchRequest, RunHostKind, RunSnapshot,
    RunsPersistenceError, RunsServices,
};

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

const PROMPT: &str = "reply with the word ok";

fn live_config() -> Option<ChatHostConfig> {
    let executable = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_EXECUTABLE")?);
    let data_dir = PathBuf::from(std::env::var_os("TICKETRY_T3_LIVE_DATA_DIR")?);
    let port = std::env::var("TICKETRY_T3_LIVE_PORT").ok()?.parse().ok()?;
    assert!(
        !data_dir.to_string_lossy().contains("/.t3"),
        "never point the live test at a real T3 home"
    );
    Some(ChatHostConfig::new(executable, port, &data_dir).unwrap())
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
struct WithMaterial<'a>(&'a ChatRunHost);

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
                 VALUES (?, ?, 1, ?, ?, ?, ?, ?, 'claude', ?, 'instant', 'module:live', 80, 24,
                         't3_thread')",
                vec![
                    intent.effect_id.clone().into(),
                    intent.agent_run_id.clone().into(),
                    intent.request_id.clone().into(),
                    fixture::MODULE.into(),
                    fixture::PROJECT.into(),
                    fixture::MODULE.into(),
                    fixture::MODULE.into(),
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
        self.0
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
        .and_then(|row| row.try_get_by_index(0).ok())
}

#[tokio::test]
#[ignore = "needs the pinned t3 binary and a Claude sign-in; set TICKETRY_T3_LIVE_*"]
async fn a_lost_launch_reply_is_adopted_after_turn_one_without_a_second_send() {
    let Some(config) = live_config() else {
        eprintln!("TICKETRY_T3_LIVE_* not set; skipped");
        return;
    };
    let (_store, database) = store().await;
    let folder = tempfile::tempdir().unwrap();
    let folder_path = folder.path().canonicalize().unwrap();
    let folder_text = folder_path.to_string_lossy().into_owned();
    let supervisor = ChatHostSupervisor::start(config.with_run_store(database.clone()));
    let mut status = supervisor.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(90),
        status.wait_for(|s| *s == ChatHostStatus::Ready),
    )
    .await
    .expect("Ready")
    .unwrap();

    // The first host loses T3's answer.
    let first = ChatRunHost::new(supervisor.clone(), database.clone(), None);
    let dropped = Arc::new(AtomicBool::new(false));
    let flag = dropped.clone();
    first.set_after_reply_checkpoint(Some(Arc::new(move || !flag.swap(true, Ordering::SeqCst))));
    let seed = uuid::Uuid::new_v4().simple().to_string();
    let prepared = RunsServices::new(database.clone())
        .effects()
        .prepare_launch_with(
            PrepareLaunchRequest {
                intent: LaunchIntent {
                    effect_id: uuid::Uuid::new_v4().simple().to_string(),
                    agent_run_id: format!("live-{seed}"),
                    automation_attempt_id: None,
                    request_id: format!("live-request-{seed}"),
                    project_id: fixture::PROJECT.to_owned(),
                    issue_id: fixture::MODULE.to_owned(),
                    scope: "instant".to_owned(),
                    provider: Some("claude".to_owned()),
                    target_kind: "module".to_owned(),
                    target_id: fixture::MODULE.to_owned(),
                    policy_reference: None,
                    host: RunHostKind::T3Thread,
                },
                snapshot: RunSnapshot {
                    cwd: Some(folder_text.clone()),
                    initial_prompt: Some(PROMPT.to_owned()),
                    ..RunSnapshot::default()
                },
            },
            &WithMaterial(&first),
        )
        .await
        .unwrap();
    let effect = prepared.effect;
    RunsServices::new(database.clone())
        .effects()
        .claim(&effect.effect_id, "live-owner", 120)
        .await
        .unwrap();
    let started = first
        .start(ChatStartRequest {
            agent_run_id: effect.agent_run_id.clone(),
            effect_id: effect.effect_id.clone(),
            lease_owner: "live-owner".into(),
            project_id: fixture::PROJECT.into(),
            worktree_path: folder_text.clone(),
            provider: "claude".into(),
            model: None,
            prompt: PROMPT.into(),
            ticket: None,
        })
        .await;
    assert!(
        matches!(started, Err(RunHostError::Pending { .. })),
        "{started:?}"
    );
    assert!(dropped.load(Ordering::SeqCst), "the checkpoint ran");
    drop(first);

    // A restarted host waits for turn 1 to finish, then recovers.
    let second = ChatRunHost::new(supervisor.clone(), database.clone(), None);
    let mut finished = None;
    for _ in 0..90 {
        if let Some(statuses) = second.t3_run_statuses(&effect.agent_run_id).await {
            if statuses.first().is_some_and(|s| {
                matches!(
                    s.as_str(),
                    "completed" | "failed" | "interrupted" | "cancelled"
                )
            }) {
                finished = statuses.first().cloned();
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    eprintln!("turn 1 status before recovery: {finished:?}");
    database
        .execute_unprepared(
            "UPDATE runs_launch_effects SET lease_expires_at = '2000-01-01 00:00:00'
             WHERE state = 'leased'",
        )
        .await
        .unwrap();
    ChatLaunchRecovery::new(second.clone()).reconcile().await;

    let thread = text(
        &database,
        &format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{}'",
            effect.agent_run_id
        ),
    )
    .await
    .unwrap();
    let shape: String = thread
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { 'x' } else { c })
        .collect();
    eprintln!("thread id shape: {shape}");
    assert_eq!(
        text(
            &database,
            &format!(
                "SELECT state FROM runs_launch_effects WHERE effect_id = '{}'",
                effect.effect_id
            )
        )
        .await
        .as_deref(),
        Some("applied")
    );
    assert!(text(
        &database,
        "SELECT runtime_evidence FROM runs_launch_effects"
    )
    .await
    .unwrap_or_default()
    .contains("\"adopted\":true"));
    assert_eq!(
        text(
            &database,
            "SELECT COUNT(*) || ':' || MIN(state) FROM t3_thread_commands WHERE kind = 'launch_thread'"
        )
        .await
        .as_deref(),
        Some("1:accepted")
    );
    assert!(
        finished.is_some(),
        "turn 1 did not finish within three minutes"
    );
    supervisor.shutdown().await;
}

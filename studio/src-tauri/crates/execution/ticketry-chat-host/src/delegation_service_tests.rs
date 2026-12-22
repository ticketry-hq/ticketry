//! The delegation service against the fake T3 and a Ticketry store: the
//! parent is a live ticket Chat run on the module, the subtask its child
//! task.

use std::sync::atomic::Ordering;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_launch::{DelegationRequest, DelegationState};

use crate::delegation_commands::DelegatedTask;
use crate::test_chat_fake::{running_parent, ChatFixture};
use crate::test_store::{MODULE, PROJECT};

const PARENT_RUN: &str = "parent-run";
const PARENT_THREAD: &str = "parent-4086";
const TASK: &str = "33333333333333333333333333333333";

async fn exec(database: &DatabaseConnection, sql: &str, values: Vec<sea_orm::Value>) {
    database
        .execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite, sql, values))
        .await
        .unwrap();
}

/// A ready chat host with a live ticket Chat parent on the module whose
/// thread has one running turn.
async fn fixture() -> ChatFixture {
    let fixture = ChatFixture::start_with(|database| {
        Some(crate::run_grant::TicketRunAuthority {
            run_authority: ticketry_runs::RunAuthority::new(database),
            operations: Vec::new(),
            hook_runner: "/hook".into(),
            data_directory: "/data".into(),
        })
    })
    .await;
    fixture.host.names.set();
    let database = &fixture.database;
    database
        .execute_unprepared(
            "ALTER TABLE worktracker_issue ADD COLUMN parent_id TEXT;
             ALTER TABLE worktracker_issue ADD COLUMN is_archived BOOL;",
        )
        .await
        .unwrap();
    exec(
        database,
        "UPDATE worktracker_issue SET parent_id = ? WHERE id = ?",
        vec![MODULE.into(), TASK.into()],
    )
    .await;
    exec(
        database,
        "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, host,
                                 t3_environment_id, t3_thread_id, launch_model, cwd)
         VALUES (?, ?, 'codex', 'running', '2026-12-21T00:00:00Z', 'task', 't3_thread',
                 'env-fake', ?, 'gpt-5.4', '/work')",
        vec![PARENT_RUN.into(), MODULE.into(), PARENT_THREAD.into()],
    )
    .await;
    fixture
        .chat
        .threads
        .lock()
        .unwrap()
        .insert(PARENT_THREAD.into(), running_parent(PARENT_THREAD));
    fixture
}

fn request(client_request: &str) -> DelegationRequest {
    DelegationRequest {
        parent_agent_run_id: PARENT_RUN.into(),
        parent_issue_id: MODULE.into(),
        parent_key: "CDN-1".into(),
        project_id: PROJECT.into(),
        target_issue_id: TASK.into(),
        target_key: "CDN-2".into(),
        brief: "Write the tests.".into(),
        client_request_id: client_request.into(),
        model: None,
        policy_provider: "codex".into(),
    }
}

async fn journal_state(fixture: &ChatFixture) -> Option<String> {
    fixture
        .text("SELECT state FROM t3_delegations")
        .await
}

#[tokio::test]
async fn a_delegation_binds_one_task_run_to_the_verified_child() {
    let fixture = fixture().await;
    let report = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    assert_eq!(report.state, DelegationState::Launched);
    let payload: serde_json::Value = serde_json::from_str(
        &fixture.text("SELECT payload FROM t3_delegations").await.unwrap(),
    )
    .unwrap();
    let task = DelegatedTask::from_payload(&payload).unwrap();
    assert_eq!(report.command_id, task.command_id);
    assert_eq!(report.delegated_task_id, Some(task.task_id()));
    assert_eq!(report.child_thread_id, Some(task.child_thread_id()));
    assert_eq!(report.environment_id, "env-fake");
    assert_eq!(payload["completionWake"], "always");
    assert_eq!(payload["parentRunId"], "run:thread:parent-4086:ordinal:1");
    assert!(payload["task"]
        .as_str()
        .unwrap()
        .contains("The agent working on CDN-1 delegated subtask CDN-2"));

    let run = &report.agent_run_id;
    let fixture = &fixture;
    let row = |column: &str| {
        let sql = format!("SELECT {column} FROM agent_runs WHERE id = '{run}'");
        async move { fixture.text(&sql).await }
    };
    assert_eq!(row("issue_id").await.as_deref(), Some(TASK));
    assert_eq!(row("scope").await.as_deref(), Some("task"));
    assert_eq!(row("host").await.as_deref(), Some("t3_thread"));
    assert_eq!(row("agent").await.as_deref(), Some("codex"));
    assert_eq!(row("t3_environment_id").await.as_deref(), Some("env-fake"));
    assert_eq!(
        row("t3_thread_id").await,
        Some(task.child_thread_id())
    );
    assert_eq!(
        fixture
            .text(&format!(
                "SELECT state FROM runs_launch_effects WHERE agent_run_id = '{run}'"
            ))
            .await
            .as_deref(),
        Some("applied")
    );
    assert_eq!(journal_state(&fixture).await.as_deref(), Some("bound"));
    assert_eq!(fixture.chat.delegation.received.load(Ordering::SeqCst), 1);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_run_servers")
            .await,
        0,
        "the child inherits the parent's run server"
    );
}

#[tokio::test]
async fn the_same_request_is_answered_again_without_a_second_delegation() {
    let fixture = fixture().await;
    let first = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    let again = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    assert_eq!(first, again);
    assert_eq!(fixture.chat.delegation.received.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM agent_runs").await, 2);

    let mut changed = request("req-1");
    changed.brief = "Something else.".into();
    let refused = fixture.host.delegate_subtask(changed).await.unwrap_err();
    assert_eq!(refused.code, "client_request_conflict");
}

#[tokio::test]
async fn a_subtask_with_a_live_run_is_not_delegated_again() {
    let fixture = fixture().await;
    fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    let refused = fixture
        .host
        .delegate_subtask(request("req-2"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, "subtask_busy");
    assert_eq!(fixture.chat.delegation.received.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_refused_request_ends_the_delegation_and_frees_the_subtask() {
    let fixture = fixture().await;
    fixture.chat.delegation.refuse.store(true, Ordering::SeqCst);
    let refused = fixture
        .host
        .delegate_subtask(request("req-1"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, "delegation_refused");
    assert_eq!(journal_state(&fixture).await.as_deref(), Some("rejected"));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM agent_runs").await, 1);
    let again = fixture
        .host
        .delegate_subtask(request("req-1"))
        .await
        .unwrap_err();
    assert_eq!(again.code, "delegation_refused");
    fixture.chat.delegation.refuse.store(false, Ordering::SeqCst);
    let fresh = fixture.host.delegate_subtask(request("req-2")).await.unwrap();
    assert_eq!(fresh.state, DelegationState::Launched);
}

#[tokio::test]
async fn a_lost_reply_is_settled_from_the_projections() {
    let fixture = fixture().await;
    fixture.chat.delegation.drop_reply.store(true, Ordering::SeqCst);
    let report = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    assert_eq!(report.state, DelegationState::Launched);
    assert_eq!(fixture.chat.delegation.received.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_child_not_yet_shown_is_pending_and_bound_on_the_next_call() {
    let fixture = fixture().await;
    fixture.chat.delegation.hold_child.store(true, Ordering::SeqCst);
    fixture.chat.delegation.drop_reply.store(true, Ordering::SeqCst);
    let pending = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    assert_eq!(pending.state, DelegationState::Pending);
    assert!(pending.delegated_task_id.is_some());
    assert_eq!(pending.child_thread_id, None);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM agent_runs").await, 1);
    assert_eq!(journal_state(&fixture).await.as_deref(), Some("reserved"));
    let busy = fixture
        .host
        .delegate_subtask(request("req-2"))
        .await
        .unwrap_err();
    assert_eq!(busy.code, "subtask_busy");

    fixture.chat.delegation.release(&fixture.chat);
    fixture.chat.delegation.drop_reply.store(false, Ordering::SeqCst);
    let bound = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    assert_eq!(bound.state, DelegationState::Launched);
    assert_eq!(bound.command_id, pending.command_id);
    assert_eq!(
        fixture.chat.delegation.received.load(Ordering::SeqCst),
        2,
        "the reserved row is resent under its own command id"
    );
}

#[tokio::test]
async fn a_child_that_contradicts_the_request_is_never_bound() {
    let fixture = fixture().await;
    fixture.chat.delegation.contradict.store(true, Ordering::SeqCst);
    let refused = fixture
        .host
        .delegate_subtask(request("req-1"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, "delegation_unverified");
    assert_eq!(journal_state(&fixture).await.as_deref(), Some("failed"));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM agent_runs").await, 1);
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM runs_launch_effects").await,
        0
    );
}

#[tokio::test]
async fn a_parent_without_a_running_turn_may_not_delegate() {
    let fixture = fixture().await;
    fixture.chat.complete_turn(PARENT_THREAD);
    let refused = fixture
        .host
        .delegate_subtask(request("req-1"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, "parent_not_running");
    assert_eq!(fixture.count("SELECT COUNT(*) FROM t3_delegations").await, 0);
    assert_eq!(fixture.chat.delegation.received.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn only_the_parents_provider_and_model_are_permitted() {
    let fixture = fixture().await;
    let mut claude = request("req-1");
    claude.policy_provider = "claude".into();
    let refused = fixture.host.delegate_subtask(claude).await.unwrap_err();
    assert_eq!(refused.code, "provider_not_permitted");

    let mut model = request("req-1");
    model.model = Some("gpt-5.5".into());
    let refused = fixture.host.delegate_subtask(model).await.unwrap_err();
    assert_eq!(refused.code, "model_not_permitted");

    let mut same = request("req-1");
    same.model = Some("gpt-5.4".into());
    let launched = fixture.host.delegate_subtask(same).await.unwrap();
    assert_eq!(launched.state, DelegationState::Launched);
}

#[tokio::test]
async fn an_ended_or_foreign_caller_may_not_delegate() {
    let fixture = fixture().await;
    let mut other = request("req-1");
    other.parent_issue_id = TASK.into();
    assert_eq!(
        fixture.host.delegate_subtask(other).await.unwrap_err().code,
        "parent_mismatch"
    );
    let mut unknown = request("req-1");
    unknown.parent_agent_run_id = "nobody".into();
    assert_eq!(
        fixture.host.delegate_subtask(unknown).await.unwrap_err().code,
        "parent_not_chat"
    );
    exec(
        &fixture.database,
        "UPDATE agent_runs SET ended_at = '2026-12-21T01:00:00Z' WHERE id = ?",
        vec![PARENT_RUN.into()],
    )
    .await;
    assert_eq!(
        fixture
            .host
            .delegate_subtask(request("req-1"))
            .await
            .unwrap_err()
            .code,
        "parent_inactive"
    );
    fixture.host_went_down();
    assert_eq!(
        fixture
            .host
            .delegate_subtask(request("req-1"))
            .await
            .unwrap_err()
            .code,
        "chat_host_unavailable"
    );
}

#[tokio::test]
async fn a_subtask_archived_before_the_bind_is_not_bound() {
    let fixture = fixture().await;
    fixture.chat.delegation.hold_child.store(true, Ordering::SeqCst);
    let pending = fixture.host.delegate_subtask(request("req-1")).await.unwrap();
    assert_eq!(pending.state, DelegationState::Pending);
    exec(
        &fixture.database,
        "UPDATE worktracker_issue SET is_archived = 1 WHERE id = ?",
        vec![TASK.into()],
    )
    .await;
    fixture.chat.delegation.release(&fixture.chat);
    let refused = fixture
        .host
        .delegate_subtask(request("req-1"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, "delegation_unbound");
    assert_eq!(journal_state(&fixture).await.as_deref(), Some("failed"));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM agent_runs").await, 1);
}

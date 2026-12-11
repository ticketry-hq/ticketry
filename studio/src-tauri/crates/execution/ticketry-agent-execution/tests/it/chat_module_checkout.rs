//! A chat ticket run on a task with no worktree row runs in the module
//! checkout (D-33): its thread opens on the branch checked out there, under
//! the canonical repository root. A module folder that is not a Git checkout
//! on a branch is refused `chat_folder_not_a_checkout` before anything is
//! written, and the refusal never becomes runnable by retrying.

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use ticketry_runs::RunHostKind;
use ticketry_work_management::{record, CallerScope, LaunchPolicyDecision};

use super::chat_delivery::ChatDelivery;
use super::chat_host_fake::ready_slot;
use super::launch_delivery::{count, decision};
use super::stage_pipeline_fixture::git;

const IDENTITY: [&str; 4] = [
    "-c",
    "user.name=Fixture",
    "-c",
    "user.email=fixture@example.test",
];

/// Puts the module folder on `branch` with one commit.
fn checkout(folder: &std::path::Path, branch: &str) {
    git(folder, &["init", "-q", "-b", branch]);
    let mut commit = IDENTITY.to_vec();
    commit.extend(["commit", "-q", "--allow-empty", "-m", "base"]);
    git(folder, &commit);
}

async fn chat_decision(chat: &ChatDelivery, id: &str, scope: CallerScope) -> LaunchPolicyDecision {
    record(
        &chat.database,
        &LaunchPolicyDecision {
            chat_environment_id: None,
            decision_id: id.to_owned(),
            idempotency_key: format!("key-{id}"),
            caller_scope: scope,
            host: Some("t3_thread".to_owned()),
            ..decision()
        },
    )
    .await
    .unwrap()
}

async fn cwd(chat: &ChatDelivery, run: &str) -> String {
    let row = chat
        .database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT cwd FROM agent_runs WHERE id = ?",
            [run.into()],
        ))
        .await
        .unwrap()
        .unwrap();
    row.try_get::<String>("", "cwd").unwrap()
}

/// Run now and Run item (an interactive launch) alike.
#[tokio::test]
async fn run_now_and_run_item_without_a_worktree_open_the_thread_on_the_module_branch() {
    for (scope, id) in [
        (CallerScope::RunNow, "decision-module-run-now"),
        (CallerScope::Interactive, "decision-module-run-item"),
    ] {
        let chat = ChatDelivery::with(ready_slot()).await;
        chat.without_worktree().await;
        checkout(chat.module_folder(), "feature/module-work");
        let decision = chat_decision(&chat, id, scope).await;

        let launched = chat.deliver(&decision).await.unwrap();

        assert_eq!(launched.host, RunHostKind::T3Thread, "{scope:?}");
        let starts = chat.host.started();
        assert_eq!(starts.len(), 1, "{scope:?}");
        let ticket = starts[0].ticket.clone().expect("a ticket start");
        assert_eq!(ticket.branch, "feature/module-work");
        assert_eq!(
            ticket.repository_root,
            chat.module_folder()
                .canonicalize()
                .unwrap()
                .display()
                .to_string()
        );
        // The thread reports back the folder the run recorded.
        assert_eq!(
            starts[0].worktree_path,
            cwd(&chat, &launched.agent_run_id).await
        );
        assert!(chat.delivered(&decision).await);
    }
}

#[tokio::test]
async fn a_module_folder_that_is_not_a_checkout_is_refused_before_anything_is_written() {
    let chat = ChatDelivery::with(ready_slot()).await;
    chat.without_worktree().await;
    let decision = chat_decision(&chat, "decision-plain-folder", CallerScope::RunNow).await;

    assert_eq!(
        chat.deliver(&decision).await,
        Err("chat_folder_not_a_checkout".to_owned())
    );

    assert!(chat.host.started().is_empty());
    for query in [
        "SELECT COUNT(*) AS count FROM runs_launch_effects",
        "SELECT COUNT(*) AS count FROM agent_runs WHERE host = 't3_thread'",
    ] {
        assert_eq!(count(&chat.database, query).await, 0, "{query}");
    }
    assert!(
        chat.delivered(&decision).await,
        "spent: retrying cannot fix it"
    );
}

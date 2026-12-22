//! Ending a chat run settles a launch nobody is sending, leaves one another
//! owner is sending to that owner, and refuses every unsent journal row.

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_runs::{
    end_chat_run, install_chat_journal_schema, EndOfLifeOrigin, EndedLaunch, LaunchIntent,
    PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices,
};

async fn store() -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = fixture::open().await;
    install_chat_journal_schema(&database).await.unwrap();
    (directory, database)
}

/// A ticket launch: an Automation Attempt, its prepared effect and its two
/// journaled launch steps.
async fn ticket_launch(database: &DatabaseConnection, seed: &str) -> String {
    let attempt = format!(
        "{:032x}",
        seed.bytes().fold(7_u128, |hash, byte| hash.wrapping_mul(31)
            + u128::from(byte))
    );
    database
        .execute_unprepared(&format!(
            "INSERT INTO automation_attempts (id, transition_id, issue_id, from_state_id,
               to_state_id, workflow_revision, status, created_at, updated_at)
             VALUES ('{attempt}', 't', '{}', 'a', 'b', 1, 'pending', 'now', 'now')",
            fixture::TASK
        ))
        .await
        .unwrap();
    let run = format!("run-{seed}");
    RunsServices::new(database.clone())
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                effect_id: format!("effect-{seed}"),
                agent_run_id: run.clone(),
                automation_attempt_id: Some(attempt),
                request_id: format!("request-{seed}"),
                project_id: fixture::PROJECT.into(),
                issue_id: fixture::TASK.into(),
                scope: "task".into(),
                provider: Some("claude".into()),
                target_kind: "task".into(),
                target_id: fixture::TASK.into(),
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot::default(),
        })
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "INSERT INTO t3_thread_commands
               (command_id, agent_run_id, kind, thread_id, payload_digest, created_at,
                launch_step)
             VALUES ('create-{seed}', '{run}', 'launch_thread', 't', 'd', 'now', 1),
                    ('first-{seed}', '{run}', 'dispatch_message', 't', 'd', 'now', 2)"
        ))
        .await
        .unwrap();
    run
}

async fn rows(database: &DatabaseConnection, sql: &str) -> Vec<String> {
    database
        .query_all_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
        .await
        .unwrap()
        .iter()
        .map(|row| row.try_get_by_index::<String>(0).unwrap())
        .collect()
}

async fn effect(database: &DatabaseConnection, run: &str) -> String {
    rows(
        database,
        &format!(
            "SELECT state || ':' || COALESCE(last_error_code, '-') || ':'
                    || COALESCE(lease_owner, '-')
             FROM runs_launch_effects WHERE agent_run_id = '{run}'"
        ),
    )
    .await
    .remove(0)
}

async fn lease(database: &DatabaseConnection, run: &str, owner: &str, expires: &str) {
    database
        .execute_unprepared(&format!(
            "UPDATE runs_launch_effects SET state = 'leased', lease_owner = '{owner}',
               lease_expires_at = '{expires}' WHERE agent_run_id = '{run}'"
        ))
        .await
        .unwrap();
}

fn live() -> String {
    (chrono::Utc::now() + chrono::Duration::minutes(5))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

mod chat_run_end {
    use super::*;

    #[tokio::test]
    async fn ending_twice_records_one_fact_and_one_journal_row() {
        let (_directory, database) = store().await;
        let run = ticket_launch(&database, "twice").await;
        let events = format!(
            "SELECT CAST(COUNT(*) AS TEXT) FROM runs_status_events WHERE agent_run_id = '{run}'"
        );
        let first = end_chat_run(&database, &run, EndOfLifeOrigin::PersonStopAction, None)
            .await
            .unwrap();
        let after_first = rows(&database, &events).await;
        let second = end_chat_run(&database, &run, EndOfLifeOrigin::PersonStopAction, None)
            .await
            .unwrap();
        assert!(!first.already_ended);
        assert_eq!(first.launch, EndedLaunch::Settled);
        assert!(second.already_ended);
        assert_eq!(second.launch, EndedLaunch::None);
        assert_eq!(
            rows(&database, &events).await,
            after_first,
            "no second fact"
        );
        assert_eq!(
            rows(&database, "SELECT agent_run_id FROM t3_cleanup_journal").await,
            [run.clone()]
        );
        assert_eq!(
            rows(
                &database,
                "SELECT status FROM agent_runs WHERE ended_at IS NOT NULL"
            )
            .await
            .len(),
            1
        );
    }

    #[tokio::test]
    async fn a_prepared_launch_is_settled_and_its_launch_steps_rejected() {
        let (_directory, database) = store().await;
        let run = ticket_launch(&database, "prep").await;
        end_chat_run(&database, &run, EndOfLifeOrigin::WorkflowDecision, None)
            .await
            .unwrap();
        assert_eq!(
            effect(&database, &run).await,
            "failed:run_ended_before_launch:-"
        );
        assert_eq!(
            rows(
                &database,
                "SELECT command_id || ':' || state || ':' || error
                 FROM t3_thread_commands ORDER BY command_id"
            )
            .await,
            [
                "create-prep:rejected:run_ended",
                "first-prep:rejected:run_ended"
            ]
        );
        assert_eq!(
            rows(&database, "SELECT status FROM automation_attempts").await,
            ["failed"]
        );
    }

    #[tokio::test]
    async fn a_launch_another_owner_is_sending_is_left_to_that_owner() {
        let (_directory, database) = store().await;
        let run = ticket_launch(&database, "held").await;
        lease(&database, &run, "sender", &live()).await;
        let end = end_chat_run(&database, &run, EndOfLifeOrigin::PersonStopAction, None)
            .await
            .unwrap();
        assert_eq!(end.launch, EndedLaunch::LeftToHolder);
        assert_eq!(effect(&database, &run).await, "leased:-:sender");
        assert_eq!(
            rows(
                &database,
                "SELECT state FROM t3_thread_commands ORDER BY command_id"
            )
            .await,
            ["rejected", "rejected"]
        );
        assert_eq!(
            rows(&database, "SELECT status FROM automation_attempts").await,
            ["pending"]
        );
    }
}

mod launch_end_settlement {
    use super::*;

    #[tokio::test]
    async fn an_expired_lease_or_the_callers_own_is_settled() {
        let (_directory, database) = store().await;
        let expired = ticket_launch(&database, "exp").await;
        lease(&database, &expired, "sender", "2000-01-01 00:00:00").await;
        let own = ticket_launch(&database, "own").await;
        lease(&database, &own, "me", &live()).await;
        let expired_end =
            end_chat_run(&database, &expired, EndOfLifeOrigin::PersonStopAction, None)
                .await
                .unwrap();
        let own_end = end_chat_run(
            &database,
            &own,
            EndOfLifeOrigin::WorkflowDecision,
            Some("me"),
        )
        .await
        .unwrap();
        assert_eq!(expired_end.launch, EndedLaunch::Settled);
        assert_eq!(own_end.launch, EndedLaunch::Settled);
        for run in [&expired, &own] {
            assert_eq!(
                effect(&database, run).await,
                "failed:run_ended_before_launch:-"
            );
        }
    }

    #[tokio::test]
    async fn a_sender_that_finds_the_end_settles_its_own_launch_and_keeps_the_outcome() {
        let (_directory, database) = store().await;
        let run = ticket_launch(&database, "fence").await;
        lease(&database, &run, "sender", &live()).await;
        let first = end_chat_run(&database, &run, EndOfLifeOrigin::PersonStopAction, None)
            .await
            .unwrap();
        assert_eq!(first.launch, EndedLaunch::LeftToHolder);
        let status = format!("SELECT status FROM agent_runs WHERE id = '{run}'");
        let ended_status = rows(&database, &status).await;
        let sender = end_chat_run(
            &database,
            &run,
            EndOfLifeOrigin::Unattributed,
            Some("sender"),
        )
        .await
        .unwrap();
        assert!(sender.already_ended);
        assert_eq!(sender.launch, EndedLaunch::Settled);
        assert_eq!(
            effect(&database, &run).await,
            "failed:run_ended_before_launch:-"
        );
        assert_eq!(rows(&database, &status).await, ended_status);
    }

    #[tokio::test]
    async fn a_run_without_an_unsettled_launch_settles_nothing() {
        let (_directory, database) = store().await;
        fixture::insert_run(&database, "run-bare", fixture::TASK, "2026-12-08T00:00:00Z").await;
        let end = end_chat_run(
            &database,
            "run-bare",
            EndOfLifeOrigin::PersonStopAction,
            None,
        )
        .await
        .unwrap();
        assert_eq!(end.launch, EndedLaunch::None);
    }
}

#[tokio::test]
async fn closing_an_ended_chat_records_its_author_and_owes_settlement_only_with_a_thread() {
    use ticketry_runs::{close_chat_run, due_thread_settlements};

    let (_directory, database) = store().await;
    for (seed, thread) in [("with-thread", "'t'"), ("no-thread", "NULL")] {
        let run = ticket_launch(&database, seed).await;
        database
            .execute_unprepared(&format!(
                "UPDATE agent_runs SET ended_at = '2026-12-09T00:00:00Z',
             t3_environment_id = 'env', t3_thread_id = {thread} WHERE id = '{run}'"
            ))
            .await
            .unwrap();
        close_chat_run(&database, &run).await.unwrap();
        assert_eq!(
            rows(
                &database,
                &format!(
                    "SELECT closed_by FROM agent_runs WHERE id = '{run}' AND closed_at IS NOT NULL"
                )
            )
            .await,
            ["person"]
        );
    }
    let debt = due_thread_settlements(&database, "env").await.unwrap();
    assert_eq!(debt.len(), 1);
    assert_eq!(debt[0].agent_run_id, "run-with-thread");
    assert_eq!(debt[0].thread_id, "t");
    assert_eq!(debt[0].attempts, 0);
    close_chat_run(&database, "run-with-thread").await.unwrap();
    assert_eq!(
        due_thread_settlements(&database, "env").await.unwrap(),
        debt
    );
    assert!(
        rows(&database, "SELECT agent_run_id FROM t3_cleanup_journal")
            .await
            .is_empty()
    );
}

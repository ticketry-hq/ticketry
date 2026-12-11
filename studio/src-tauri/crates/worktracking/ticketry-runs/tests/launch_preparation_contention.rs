#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;
use sea_orm::{
    ConnectionTrait, Database, SqliteTransactionMode, TransactionOptions, TransactionTrait,
};
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunSnapshot, RunsServices};

#[tokio::test]
async fn preparation_waits_for_an_existing_writer_instead_of_reporting_an_identity_collision() {
    let (directory, database) = fixture::open().await;
    database
        .execute_unprepared("PRAGMA journal_mode=WAL")
        .await
        .unwrap();
    let other = Database::connect(format!(
        "sqlite:{}?mode=rw",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    let writer = other
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await
        .unwrap();
    writer
        .execute_unprepared("UPDATE worktracker_issue SET type=type")
        .await
        .unwrap();
    let services = RunsServices::new(database);
    let request = PrepareLaunchRequest {
        intent: LaunchIntent {
            chat_environment_id: None,
            effect_id: "writer-probe-effect".into(),
            agent_run_id: "writer-probe-run".into(),
            automation_attempt_id: None,
            request_id: "writer-probe-request".into(),
            project_id: fixture::PROJECT.into(),
            issue_id: fixture::TASK.into(),
            scope: "task".into(),
            provider: Some("codex".into()),
            target_kind: "task".into(),
            target_id: fixture::TASK.into(),
            policy_reference: None,
            host: ticketry_runs::RunHostKind::Terminal,
        },
        snapshot: RunSnapshot::default(),
    };
    let preparation = services.effects().prepare_launch(request.clone());
    tokio::pin!(preparation);
    let early = tokio::time::timeout(std::time::Duration::from_millis(150), &mut preparation).await;
    writer.commit().await.unwrap();
    match early {
        Ok(result) => {
            let after_release = services.effects().prepare_launch(request.clone()).await;
            panic!("Launch preparation returned while another writer held the database: {result:?}; after releasing writer: {after_release:?}");
        }
        Err(_) => {}
    }
    let prepared = preparation.await.unwrap();
    assert!(!prepared.reused);
    let reused = services.effects().prepare_launch(request).await.unwrap();
    assert!(reused.reused);
    assert_eq!(prepared.effect.agent_run_id, reused.effect.agent_run_id);
}

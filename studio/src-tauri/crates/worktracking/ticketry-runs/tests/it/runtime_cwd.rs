use sea_orm::{ActiveModelTrait, ActiveValue::Set, ConnectionTrait, Database, Schema};
use ticketry_entities::agent_run;
use ticketry_runs::RunsServices;

#[tokio::test]
async fn runtime_directory_replaces_preparation_snapshot_and_is_read_back() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    let backend = database.get_database_backend();
    database
        .execute_unprepared("CREATE TABLE worktracker_issue (id TEXT PRIMARY KEY); INSERT INTO worktracker_issue VALUES ('task');")
        .await.unwrap();
    database
        .execute(&Schema::new(backend).create_table_from_entity(agent_run::Entity))
        .await
        .unwrap();
    agent_run::ActiveModel {
        id: Set("runtime-run".into()),
        issue_id: Set("task".into()),
        agent: Set(Some("codex".into())),
        status: Set("running".into()),
        started_at: Set("2026-10-14T00:00:00Z".into()),
        scope: Set("task".into()),
        launch_unattended: Set(false),
        cwd: Set(Some("/isolated/child".into())),
        ..Default::default()
    }
    .insert(&database)
    .await
    .unwrap();
    let services = RunsServices::new(database);
    for _ in 0..2 {
        services
            .lifecycle()
            .record_runtime_directory("runtime-run", "/shared/checkout")
            .await
            .unwrap();
        let run = services
            .queries()
            .runs()
            .find("runtime-run")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(run.cwd.as_deref(), Some("/shared/checkout"));
    }
    assert!(services
        .lifecycle()
        .record_runtime_directory("missing-run", "/shared/checkout")
        .await
        .is_err());
}

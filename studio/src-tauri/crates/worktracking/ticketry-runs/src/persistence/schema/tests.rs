use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};

use super::*;

#[tokio::test]
async fn an_upgraded_store_gains_the_first_turn_marker_empty() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT);
             INSERT INTO agent_runs VALUES ('run-1', 'running');",
        )
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT t3_first_turn_pending_at FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<Option<String>>("", "t3_first_turn_pending_at")
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn an_upgraded_store_gains_the_closed_marker_empty() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT);
             INSERT INTO agent_runs VALUES ('run-1', 'terminated');",
        )
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT closed_at FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<Option<String>>("", "closed_at").unwrap(),
        None
    );
}

#[tokio::test]
async fn an_upgrade_marks_previous_task_runs_once() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database.execute_unprepared(
        "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT, scope TEXT);
         INSERT INTO agent_runs VALUES ('old-task', 'running', 'task'), ('conversation', 'running', 'instant');",
    ).await.unwrap();

    reconcile_agent_run_columns(&database).await.unwrap();
    database
        .execute_unprepared(
            "INSERT INTO agent_runs (id, status, scope) VALUES ('added', 'running', 'task')",
        )
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();

    let rows = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT workflow_chat FROM agent_runs ORDER BY id".to_owned(),
        ))
        .await
        .unwrap();
    let roles: Vec<bool> = rows
        .iter()
        .map(|row| row.try_get("", "workflow_chat").unwrap())
        .collect();
    assert_eq!(roles, [false, false, true]);
}

#[tokio::test]
async fn stage_skill_reconciliation_preserves_existing_run_history_and_warning() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT);
        INSERT INTO agent_runs VALUES ('run-1', 'running');",
        )
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    database
        .execute_unprepared("UPDATE agent_runs SET stage_skill_availability='missing-tdd'")
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT status, stage_skill_availability FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<String>("", "status").unwrap(), "running");
    assert_eq!(
        row.try_get::<String>("", "stage_skill_availability")
            .unwrap(),
        "missing-tdd"
    );
}

#[tokio::test]
async fn conversation_title_reconciliation_preserves_rows_and_existing_overrides() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT, provider_session_id TEXT);
         INSERT INTO agent_runs VALUES ('run-1', 'running', 'thread-1');",
        )
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT id, status, provider_session_id, conversation_title FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<String>("", "id").unwrap(), "run-1");
    assert_eq!(row.try_get::<String>("", "status").unwrap(), "running");
    assert_eq!(
        row.try_get::<String>("", "provider_session_id").unwrap(),
        "thread-1"
    );
    assert_eq!(
        row.try_get::<Option<String>>("", "conversation_title")
            .unwrap(),
        None
    );
    database
        .execute_unprepared("UPDATE agent_runs SET conversation_title='My chat'")
        .await
        .unwrap();
    reconcile_agent_run_columns(&database).await.unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT conversation_title FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<String>("", "conversation_title").unwrap(),
        "My chat"
    );
}

#[tokio::test]
async fn version_one_upgrade_preserves_launch_material_and_relabels_ownership() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE worktracker_issue (id char(32) PRIMARY KEY);\n\
             INSERT INTO worktracker_issue (id) VALUES ('issue-1');\n\
             CREATE TABLE agent_runs (\n\
               id varchar PRIMARY KEY, issue_id char(32) NOT NULL, agent varchar NULL,\n\
               model varchar NULL, reasoning varchar NULL, status varchar NOT NULL,\n\
               started_at varchar NOT NULL, scope varchar NOT NULL, launch_model varchar NULL,\n\
               initial_prompt text NULL\n\
             );\n\
             INSERT INTO agent_runs\n\
               (id, issue_id, agent, model, reasoning, status, started_at, scope, launch_model, initial_prompt)\n\
             VALUES\n\
               ('run-1', 'issue-1', 'codex', 'fallback-model', 'high', 'running', 'now', 'task', 'gpt-5', 'Keep this prompt');\n\
             CREATE TABLE ticketry_runs_adoption (\n\
               singleton integer PRIMARY KEY CHECK (singleton = 1),\n\
               version integer NOT NULL CHECK (version = 1),\n\
               source_leaf varchar(255) NOT NULL, stable_digest char(64) NOT NULL,\n\
               adopted_at datetime NOT NULL\n\
             );\n\
             INSERT INTO ticketry_runs_adoption\n\
               (singleton, version, source_leaf, stable_digest, adopted_at)\n\
             VALUES (1, 1, '0015_merge_20260819_1521', 'digest', '2026-08-01');",
        )
        .await
        .unwrap();

    upgrade_v1(&database).await.unwrap();

    let ledger = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT version, adopted_at FROM ticketry_runs_adoption WHERE singleton=1".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ledger.try_get::<i32>("", "version").unwrap(), 2);
    assert_eq!(
        ledger.try_get::<String>("", "adopted_at").unwrap(),
        "2026-08-01"
    );
    let run = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT launch_model, initial_prompt, launch_reasoning, launch_unattended FROM agent_runs WHERE id='run-1'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(run.try_get::<String>("", "launch_model").unwrap(), "gpt-5");
    assert_eq!(
        run.try_get::<String>("", "initial_prompt").unwrap(),
        "Keep this prompt"
    );
    assert_eq!(
        run.try_get::<String>("", "launch_reasoning").unwrap(),
        "high"
    );
    assert!(!run.try_get::<bool>("", "launch_unattended").unwrap());
    assert!(!columns(&database, "agent_runs")
        .await
        .unwrap()
        .contains("model"));
}

/// A pre-v2 Runs store on which an earlier startup step attached a trigger to
/// `agent_runs`, as migration 0074's sprint-suggestion cleanup does.
async fn premerge_store_with_cleanup_trigger() -> sea_orm::DatabaseConnection {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE worktracker_issue (id char(32) PRIMARY KEY);\n\
             INSERT INTO worktracker_issue (id) VALUES ('issue-1');\n\
             CREATE TABLE agent_runs (\n\
               id varchar PRIMARY KEY, issue_id char(32) NOT NULL, agent varchar NULL,\n\
               status varchar NOT NULL, started_at varchar NOT NULL, scope varchar NOT NULL\n\
             );\n\
             INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope)\n\
             VALUES ('run-1', 'issue-1', 'codex', 'running', 'now', 'task');\n\
             CREATE TABLE worktracker_sprint_suggestion (id char(32) PRIMARY KEY, run_id char(32) NOT NULL);\n\
             INSERT INTO worktracker_sprint_suggestion (id, run_id) VALUES ('suggestion-1', 'run-1');\n\
             CREATE TRIGGER worktracker_sprint_suggestion_cleanup_local_source\n\
               AFTER DELETE ON agent_runs FOR EACH ROW\n\
               BEGIN DELETE FROM worktracker_sprint_suggestion WHERE run_id = OLD.id; END;\n\
             CREATE TABLE ticketry_runs_adoption (\n\
               singleton integer PRIMARY KEY CHECK (singleton = 1),\n\
               version integer NOT NULL CHECK (version = 1),\n\
               source_leaf varchar(255) NOT NULL, stable_digest char(64) NOT NULL,\n\
               adopted_at datetime NOT NULL\n\
             );\n\
             INSERT INTO ticketry_runs_adoption\n\
               (singleton, version, source_leaf, stable_digest, adopted_at)\n\
             VALUES (1, 1, '0015_merge_20260819_1521', 'digest', '2026-08-01');",
        )
        .await
        .unwrap();
    database
}

async fn assert_cleanup_trigger_survives(database: &sea_orm::DatabaseConnection) {
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'trigger'
             AND name = 'worktracker_sprint_suggestion_cleanup_local_source'
             AND tbl_name = 'agent_runs'"
                .to_owned(),
        ))
        .await
        .unwrap();
    assert!(
        installed.is_some(),
        "the rebuild dropped the agent_runs trigger"
    );
    database
        .execute_unprepared("DELETE FROM agent_runs WHERE id = 'run-1'")
        .await
        .unwrap();
    let remaining = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS remaining FROM worktracker_sprint_suggestion".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(remaining.try_get::<i64>("", "remaining").unwrap(), 0);
}

#[tokio::test]
async fn version_one_upgrade_keeps_triggers_other_steps_attached_to_agent_runs() {
    let database = premerge_store_with_cleanup_trigger().await;

    upgrade_v1(&database).await.unwrap();

    assert_cleanup_trigger_survives(&database).await;
}

#[tokio::test]
async fn django_bridge_keeps_triggers_other_steps_attached_to_agent_runs() {
    let database = premerge_store_with_cleanup_trigger().await;
    database
        .execute_unprepared("DROP TABLE ticketry_runs_adoption")
        .await
        .unwrap();

    install(&database, Some(MERGED_DJANGO_LEAF), "digest")
        .await
        .unwrap();

    assert_cleanup_trigger_survives(&database).await;
}

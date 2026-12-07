//! A Runs store last opened by main's code has no run host. Reopening it gains
//! `agent_runs.host` and the chat columns, `runs_launch_effects.host`, the
//! host-aware immutable-intent trigger and the one-run-per-thread index; every
//! existing row reads `terminal`, and a second reopen changes nothing.

mod common;

use std::path::Path;

use common::execution_legacy_fixture as fixture;
use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement};

/// Undo the run-host additions, leaving the shape main installs, including
/// main's immutable-intent trigger.
const MAIN_SHAPE: &str = r#"
DROP INDEX agent_runs_t3_thread_id;
ALTER TABLE agent_runs DROP COLUMN host;
ALTER TABLE agent_runs DROP COLUMN t3_environment_id;
ALTER TABLE agent_runs DROP COLUMN t3_thread_id;
ALTER TABLE agent_runs DROP COLUMN t3_watch_ordinal;
ALTER TABLE agent_runs DROP COLUMN t3_watch_sequence;
ALTER TABLE agent_runs DROP COLUMN t3_outside_activity_at;
DROP TRIGGER runs_launch_effect_intent_immutable;
ALTER TABLE runs_launch_effects DROP COLUMN host;
CREATE TRIGGER runs_launch_effect_intent_immutable
    BEFORE UPDATE ON runs_launch_effects
    WHEN OLD.effect_id <> NEW.effect_id
      OR OLD.intent_version <> NEW.intent_version
      OR OLD.agent_run_id <> NEW.agent_run_id
      OR OLD.automation_attempt_id IS NOT NEW.automation_attempt_id
      OR OLD.request_id <> NEW.request_id
      OR OLD.project_id <> NEW.project_id
      OR OLD.issue_id <> NEW.issue_id
      OR OLD.scope <> NEW.scope
      OR OLD.provider IS NOT NEW.provider
      OR OLD.target_kind <> NEW.target_kind
      OR OLD.target_id <> NEW.target_id
      OR OLD.policy_reference IS NOT NEW.policy_reference
    BEGIN
        SELECT RAISE(ABORT, 'launch intent is immutable');
    END;
"#;

/// A Rust-owned store with one launch effect, put back into main's shape.
async fn main_store() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    fixture::provision_current(directory.path()).await;
    ticketry_runs::adopt(directory.path()).await.unwrap();
    fixture::mutate(
        directory.path(),
        &format!(
            "INSERT INTO runs_launch_effects
               (effect_id, agent_run_id, request_id, project_id, issue_id, scope, provider,
                target_kind, target_id, state, applied_at)
             VALUES ('00000000000000000000000000002300', '{run}', 'request-host-upgrade',
                     '{project}', '{task}', 'task', 'codex', 'task', '{task}', 'applied',
                     CURRENT_TIMESTAMP);
             {MAIN_SHAPE}",
            run = fixture::CLAIMED_AGENT_RUN,
            project = fixture::PROJECT,
            task = fixture::CLAIMED_CHILD,
        ),
    )
    .await;
    let database = connect(directory.path()).await;
    assert!(!column_names(&database, "agent_runs").await.contains(&"host".to_owned()));
    assert!(!column_names(&database, "runs_launch_effects")
        .await
        .contains(&"host".to_owned()));
    database.close().await.unwrap();
    directory
}

async fn connect(directory: &Path) -> DatabaseConnection {
    Database::connect(format!(
        "sqlite:{}?mode=rw",
        directory.join("state.db").display()
    ))
    .await
    .unwrap()
}

async fn strings(database: &DatabaseConnection, sql: &str) -> Vec<String> {
    database
        .query_all_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get_by_index::<String>(0).unwrap())
        .collect()
}

async fn column_names(database: &DatabaseConnection, table: &str) -> Vec<String> {
    strings(database, &format!("SELECT name FROM pragma_table_info('{table}')")).await
}

async fn schema_text(directory: &Path) -> Vec<String> {
    let database = connect(directory).await;
    let text = strings(
        &database,
        "SELECT type || ' ' || name || ' ' || coalesce(sql, '') FROM sqlite_master \
         WHERE name LIKE 'agent_runs%' OR name LIKE 'runs_launch_effect%' ORDER BY type, name",
    )
    .await;
    database.close().await.unwrap();
    text
}

#[tokio::test]
async fn reopening_a_main_store_gains_the_run_host_and_reads_terminal() {
    let directory = main_store().await;

    ticketry_runs::ensure_adopted(directory.path()).await.unwrap();

    let database = connect(directory.path()).await;
    let run_columns = column_names(&database, "agent_runs").await;
    for column in [
        "host",
        "t3_environment_id",
        "t3_thread_id",
        "t3_watch_ordinal",
        "t3_watch_sequence",
        "t3_outside_activity_at",
    ] {
        assert!(run_columns.contains(&column.to_owned()), "{column}");
    }
    assert!(strings(&database, "SELECT DISTINCT host FROM agent_runs")
        .await
        .iter()
        .all(|host| host == "terminal"));
    assert_eq!(
        strings(&database, "SELECT host FROM runs_launch_effects").await,
        ["terminal"]
    );
    assert_eq!(
        strings(
            &database,
            "SELECT name FROM sqlite_master WHERE name='agent_runs_t3_thread_id'"
        )
        .await,
        ["agent_runs_t3_thread_id"]
    );
    // The rebuilt trigger keeps every old guard and adds the host.
    let refused = database
        .execute_unprepared("UPDATE runs_launch_effects SET host='t3_thread'")
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("launch intent is immutable"));
    let refused = database
        .execute_unprepared("UPDATE runs_launch_effects SET scope='exec'")
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("launch intent is immutable"));
    database.close().await.unwrap();

    let first = schema_text(directory.path()).await;
    ticketry_runs::ensure_adopted(directory.path()).await.unwrap();
    assert_eq!(schema_text(directory.path()).await, first);
}

#[tokio::test]
async fn the_stable_digest_is_unchanged_by_the_run_host_upgrade() {
    let directory = main_store().await;

    let before = ticketry_runs::adopt(directory.path()).await.unwrap();
    let after = ticketry_runs::adopt(directory.path()).await.unwrap();

    assert_eq!(before.stable_digest, after.stable_digest);
    let database = connect(directory.path()).await;
    assert!(column_names(&database, "agent_runs")
        .await
        .contains(&"host".to_owned()));
    database.close().await.unwrap();
}

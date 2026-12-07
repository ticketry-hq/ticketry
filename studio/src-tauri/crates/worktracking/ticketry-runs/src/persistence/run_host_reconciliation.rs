//! The run-host additions to the launch-effect journal, idempotent on every
//! open.
//!
//! `runs_launch_effects` gains `host`, the immutable-intent trigger is
//! rebuilt so `host` is part of the intent, and one chat thread can belong to
//! at most one Agent Run. A fresh install and an upgraded store both reach
//! this shape through this module, so their schema text is identical.

use sea_orm::{ConnectionTrait, DbBackend, Statement};

use super::schema::columns;
use super::RunsPersistenceError;

pub(crate) const LAUNCH_EFFECT_HOST_DEFINITION: &str = "varchar(16) NOT NULL DEFAULT 'terminal'";

const INTENT_IMMUTABLE_TRIGGER: &str = r#"CREATE TRIGGER runs_launch_effect_intent_immutable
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
      OR OLD.host <> NEW.host
    BEGIN
        SELECT RAISE(ABORT, 'launch intent is immutable');
    END"#;

const THREAD_INDEX: &str = "CREATE UNIQUE INDEX IF NOT EXISTS agent_runs_t3_thread_id \
     ON agent_runs(t3_thread_id) WHERE t3_thread_id IS NOT NULL";

/// Bring the launch-effect journal and the thread index up to the run-host
/// shape. Tables that do not exist yet are left alone; they gain the shape
/// when the call after their creation runs.
pub(crate) async fn reconcile(database: &impl ConnectionTrait) -> Result<(), RunsPersistenceError> {
    let effects = columns(database, "runs_launch_effects").await?;
    if !effects.is_empty() {
        if !effects.contains("host") {
            database
                .execute_unprepared(&format!(
                    "ALTER TABLE runs_launch_effects ADD COLUMN host {LAUNCH_EFFECT_HOST_DEFINITION};"
                ))
                .await
                .map_err(storage)?;
        }
        if installed_trigger(database).await?.as_deref() != Some(INTENT_IMMUTABLE_TRIGGER) {
            database
                .execute_unprepared(&format!(
                    "DROP TRIGGER IF EXISTS runs_launch_effect_intent_immutable;\n{INTENT_IMMUTABLE_TRIGGER};"
                ))
                .await
                .map_err(storage)?;
        }
    }
    if columns(database, "agent_runs")
        .await?
        .contains("t3_thread_id")
    {
        database
            .execute_unprepared(THREAD_INDEX)
            .await
            .map_err(storage)?;
    }
    Ok(())
}

async fn installed_trigger(
    database: &impl ConnectionTrait,
) -> Result<Option<String>, RunsPersistenceError> {
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT sql FROM sqlite_master WHERE type='trigger' \
             AND name='runs_launch_effect_intent_immutable'"
                .to_owned(),
        ))
        .await
        .map_err(storage)?;
    row.map(|row| row.try_get::<String>("", "sql").map_err(storage))
        .transpose()
}

fn storage(source: sea_orm::DbErr) -> RunsPersistenceError {
    RunsPersistenceError::storage("Run-host schema reconciliation failed", source)
}

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement};

    use super::reconcile;
    use crate::persistence::schema::reconcile_agent_run_columns;

    /// The launch-effect journal and its trigger exactly as main installs them.
    const MAIN_EFFECTS: &str = r#"
CREATE TABLE worktracker_issue (id char(32) PRIMARY KEY);
INSERT INTO worktracker_issue VALUES ('issue-1');
CREATE TABLE agent_runs (
    id varchar NOT NULL PRIMARY KEY, issue_id char(32) NOT NULL, status varchar NOT NULL,
    started_at varchar NOT NULL, scope varchar NOT NULL
);
INSERT INTO agent_runs VALUES ('run-1', 'issue-1', 'running', 'now', 'task'),
                              ('run-2', 'issue-1', 'running', 'now', 'task');
CREATE TABLE runs_launch_effects (
    effect_id char(32) PRIMARY KEY,
    intent_version integer NOT NULL DEFAULT 1 CHECK (intent_version = 1),
    agent_run_id varchar(255) NOT NULL UNIQUE,
    automation_attempt_id char(32) NULL UNIQUE,
    request_id varchar(255) NOT NULL UNIQUE,
    project_id char(32) NOT NULL,
    issue_id char(32) NOT NULL,
    scope varchar(32) NOT NULL,
    provider varchar(64) NULL,
    target_kind varchar(32) NOT NULL,
    target_id varchar(255) NOT NULL,
    policy_reference varchar(255) NULL,
    state varchar(32) NOT NULL DEFAULT 'prepared'
        CHECK (state IN ('prepared', 'leased', 'applied', 'failed', 'cleanup_pending')),
    lease_owner varchar(255) NULL,
    lease_expires_at datetime NULL,
    attempt_count integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    last_error_code varchar(64) NULL,
    last_error_message text NULL,
    runtime_evidence text NULL CHECK (runtime_evidence IS NULL OR json_valid(runtime_evidence)),
    created_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
    applied_at datetime NULL,
    CHECK ((state = 'leased') = (lease_owner IS NOT NULL AND lease_expires_at IS NOT NULL)),
    CHECK ((state = 'applied') = (applied_at IS NOT NULL))
);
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
INSERT INTO runs_launch_effects
    (effect_id, agent_run_id, request_id, project_id, issue_id, scope, target_kind, target_id)
VALUES ('effect-1', 'run-1', 'request-1', 'project-1', 'issue-1', 'task', 'terminal', 'run-1');
"#;

    async fn main_store() -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database.execute_unprepared(MAIN_EFFECTS).await.unwrap();
        database
    }

    async fn schema_text(database: &DatabaseConnection) -> Vec<String> {
        database
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT coalesce(sql, '') AS sql FROM sqlite_master ORDER BY type, name".to_owned(),
            ))
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("", "sql").unwrap())
            .collect()
    }

    async fn text(database: &DatabaseConnection, sql: &str) -> String {
        database
            .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
            .await
            .unwrap()
            .unwrap()
            .try_get_by_index::<String>(0)
            .unwrap()
    }

    #[tokio::test]
    async fn run_host_reconciliation_gives_main_effects_a_terminal_host() {
        let database = main_store().await;
        reconcile_agent_run_columns(&database).await.unwrap();
        assert_eq!(
            text(&database, "SELECT host FROM runs_launch_effects").await,
            "terminal"
        );
        assert_eq!(
            text(&database, "SELECT host FROM agent_runs WHERE id='run-1'").await,
            "terminal"
        );
    }

    #[tokio::test]
    async fn run_host_reconciliation_trigger_refuses_a_host_change() {
        let database = main_store().await;
        reconcile_agent_run_columns(&database).await.unwrap();
        let error = database
            .execute_unprepared("UPDATE runs_launch_effects SET host='t3_thread'")
            .await
            .unwrap_err();
        assert!(error.to_string().contains("launch intent is immutable"));
        database
            .execute_unprepared("UPDATE runs_launch_effects SET attempt_count=1")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn run_host_reconciliation_second_pass_changes_nothing() {
        let database = main_store().await;
        reconcile_agent_run_columns(&database).await.unwrap();
        let first = schema_text(&database).await;
        reconcile_agent_run_columns(&database).await.unwrap();
        reconcile(&database).await.unwrap();
        assert_eq!(schema_text(&database).await, first);
    }

    #[tokio::test]
    async fn run_host_reconciliation_refuses_two_runs_on_one_thread() {
        let database = main_store().await;
        reconcile_agent_run_columns(&database).await.unwrap();
        database
            .execute_unprepared("UPDATE agent_runs SET t3_thread_id='thread-1' WHERE id='run-1'")
            .await
            .unwrap();
        assert!(database
            .execute_unprepared("UPDATE agent_runs SET t3_thread_id='thread-1' WHERE id='run-2'")
            .await
            .is_err());
    }

    #[tokio::test]
    async fn run_host_reconciliation_leaves_missing_tables_alone() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        reconcile(&database).await.unwrap();
        assert!(schema_text(&database).await.is_empty());
    }
}

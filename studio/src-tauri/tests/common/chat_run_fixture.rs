//! A Runs store with one chat run and one terminal run, for the chat patches
//! of `update_agent_run` (`ticketry-terminal`'s `instant_run_ticket` tests).
//! It lives here, beside the store it extends, so raw test SQL stays out of
//! the audited terminal modules.
#![allow(dead_code)]

use sea_orm::{ConnectionTrait, DatabaseConnection};

#[path = "runs_status_fixture.rs"]
mod fixture;

pub(super) const CHAT: &str = "chat-run";
pub(super) const TERMINAL: &str = "terminal-run";

pub(super) async fn open() -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = fixture::open().await;
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, host,
                                     t3_environment_id, t3_thread_id, lifecycle_state)
             VALUES ('{CHAT}', '{module}', 'claude', 'running', '2026-12-07T00:00:00Z',
                     'instant', 't3_thread', 'env', 'thread', 'working'),
                    ('{TERMINAL}', '{module}', 'claude', 'running', '2026-12-07T00:00:00Z',
                     'instant', 'terminal', NULL, NULL, 'working')",
            module = fixture::MODULE,
        ))
        .await
        .unwrap();
    (directory, database)
}

/// The private launch material a rename checks, for both runs.
pub(super) async fn add_launch_material(database: &DatabaseConnection) {
    database
        .execute_unprepared(&format!(
            "CREATE TABLE terminal_launch_material (
               effect_id TEXT PRIMARY KEY, agent_run_id TEXT NOT NULL UNIQUE,
               schema_version INTEGER NOT NULL, request_id TEXT NOT NULL UNIQUE,
               issue_id TEXT NOT NULL, project_id TEXT NOT NULL, module_id TEXT NOT NULL,
               task_id TEXT NOT NULL, provider TEXT, profile TEXT, model TEXT, reasoning TEXT,
               scope TEXT NOT NULL, doc_rel_path TEXT, prompt TEXT, resume_from_agent_run_id TEXT,
               required_skills TEXT NOT NULL, working_directory_identity TEXT NOT NULL,
               design_directory_identity TEXT, initial_columns INTEGER NOT NULL,
               initial_rows INTEGER NOT NULL, created_at TEXT NOT NULL,
               host TEXT NOT NULL DEFAULT 'terminal');
             INSERT INTO terminal_launch_material (
               effect_id, agent_run_id, schema_version, request_id, issue_id, project_id,
               module_id, task_id, scope, prompt, required_skills, working_directory_identity,
               initial_columns, initial_rows, created_at, host)
             SELECT 'effect-' || id, id, 1, 'request-' || id, issue_id, '{project}', '{module}',
                    issue_id, 'instant', 'Hello', '[]', '/private/repo', 80, 24, started_at, host
             FROM agent_runs WHERE id IN ('{CHAT}', '{TERMINAL}')",
            project = fixture::PROJECT,
            module = fixture::MODULE,
        ))
        .await
        .unwrap();
}

/// The chat ended a while ago, without a frame of its own.
pub(super) async fn mark_ended(database: &DatabaseConnection) {
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET ended_at = '2026-12-07T10:00:00Z' WHERE id = '{CHAT}'"
        ))
        .await
        .unwrap();
}

/// Every write to the status stream fails from here on.
pub(super) async fn refuse_status_events(database: &DatabaseConnection) {
    database
        .execute_unprepared(
            "CREATE TRIGGER refuse_events BEFORE INSERT ON runs_status_events
             BEGIN SELECT RAISE(ABORT, 'stream unavailable'); END",
        )
        .await
        .unwrap();
}

pub(super) async fn text(database: &DatabaseConnection, sql: &str) -> Option<String> {
    database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            sql.to_owned(),
        ))
        .await
        .unwrap()
        .and_then(|row| row.try_get_by_index::<Option<String>>(0).unwrap())
}

pub(super) async fn count(database: &DatabaseConnection, sql: &str) -> i64 {
    database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            sql.to_owned(),
        ))
        .await
        .unwrap()
        .map(|row| row.try_get_by_index::<i64>(0).unwrap())
        .unwrap_or(0)
}

pub(super) fn code(error: &seaography::async_graphql::Error) -> String {
    error
        .extensions
        .as_ref()
        .and_then(|extensions| extensions.get("code"))
        .map(|code| code.to_string().trim_matches('"').to_owned())
        .unwrap_or_default()
}

/// Ends the chat run and marks activity after its end.
pub(super) async fn mark_outside_activity(database: &DatabaseConnection, at: &str) {
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET t3_outside_activity_at = '{at}',
                                   ended_at = '2026-12-07T10:00:00+00:00', status = 'terminated'
             WHERE id = '{CHAT}'"
        ))
        .await
        .unwrap();
}

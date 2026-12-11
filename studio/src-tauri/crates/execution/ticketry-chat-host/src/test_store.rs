//! A minimal Ticketry store for chat-host unit tests: the Runs fixture, the
//! chat journal tables, the Board Move receipts and the terminal launch
//! material table.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

pub(crate) use fixture::{MODULE, PROJECT};

pub(crate) async fn open() -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = fixture::open().await;
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    ticketry_runs::install_board_chat_move_receipts(&database)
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

async fn run(database: &DatabaseConnection, sql: &str, values: Vec<sea_orm::Value>) {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            sql,
            values,
        ))
        .await
        .unwrap();
}

pub(crate) async fn insert_chat_run(
    database: &DatabaseConnection,
    id: &str,
    environment: &str,
    thread: Option<&str>,
) {
    run(
        database,
        "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, host,
                                 t3_environment_id, t3_thread_id)
         VALUES (?, ?, 'claude', 'running', '2026-12-07T00:00:00Z', 'instant', 't3_thread', ?, ?)",
        vec![
            id.into(),
            MODULE.into(),
            environment.into(),
            thread.map(str::to_owned).into(),
        ],
    )
    .await;
}

/// Model the durable record left by an already-started fake run.
pub(crate) async fn record_applied_chat_launch(database: &DatabaseConnection, id: &str) {
    run(
        database,
        "INSERT INTO runs_launch_effects
          (effect_id, agent_run_id, request_id, project_id, issue_id, scope, provider,
           target_kind, target_id, state, host)
         VALUES (?, ?, ?, ?, ?, 'instant', 'claude', 'module', ?, 'applied', 't3_thread')",
        vec![
            id.into(),
            id.into(),
            id.into(),
            PROJECT.into(),
            MODULE.into(),
            MODULE.into(),
        ],
    )
    .await;
}

pub(crate) async fn insert_terminal_run(database: &DatabaseConnection, id: &str) {
    run(
        database,
        "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope)
         VALUES (?, ?, 'claude', 'running', '2026-12-07T00:00:00Z', 'instant')",
        vec![id.into(), MODULE.into()],
    )
    .await;
}

/// One value from the first row of `sql`.
pub(crate) async fn scalar<T: sea_orm::TryGetable>(
    database: &DatabaseConnection,
    sql: &str,
) -> Option<T> {
    database
        .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
        .await
        .unwrap()
        .map(|row| row.try_get_by_index::<T>(0).unwrap())
}

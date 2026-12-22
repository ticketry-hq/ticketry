use std::collections::BTreeSet;

use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};

use super::{RunsPersistenceError, RunsPersistenceErrorCode};

pub const VERSION: i32 = 2;
pub const CURRENT_DJANGO_LEAF: &str = "0013_agentrun_launch_configuration_snapshot";
pub const LEGACY_TERMINAL_DJANGO_LEAF: &str = "0015_agentrun_initial_prompt";
pub const MERGED_DJANGO_LEAF: &str = "0015_merge_20260819_1521";
pub const FINAL_DJANGO_LEAF: &str = "0017_agentrun_launch_unattended";

pub const AUTHORED_TABLES: &[&str] = &[
    "agent_runs",
    "automation_attempts",
    "runs_status_events",
    "runs_project_compaction_watermarks",
    "runs_launch_effects",
];

pub const AGENT_RUN_COLUMNS: &[&str] = &[
    "id",
    "issue_id",
    "ticket_seq",
    "agent",
    "status",
    "started_at",
    "ended_at",
    "exit_code",
    "error",
    "cwd",
    "provider_session_id",
    "lifecycle_state",
    "lifecycle_updated_at",
    "design_dir",
    "resumed_from",
    "scope",
    "launch_state",
    "launch_model",
    "initial_prompt",
    "launch_reasoning",
    "launch_unattended",
    "attention_reason",
    "conversation_title",
    "stage_skill_availability",
    "host",
    "t3_environment_id",
    "t3_thread_id",
    "t3_watch_ordinal",
    "t3_watch_sequence",
    "t3_outside_activity_at",
    "mcp_handshake_at",
    "mcp_handshake_cwd",
    "t3_first_turn_pending_at",
    "closed_at",
    "closed_by",
    "reopened_at",
];

/// Additive `agent_runs` columns. The definitions are the exact text both
/// the rebuild DDL and `ALTER TABLE … ADD COLUMN` use, so a fresh store and an
/// upgraded store have one column shape.
pub(crate) const AGENT_RUN_RECONCILED_COLUMNS: &[(&str, &str)] = &[
    ("attention_reason", "text NULL"),
    ("conversation_title", "text NULL"),
    ("stage_skill_availability", "text NULL"),
    ("host", "varchar(16) NOT NULL DEFAULT 'terminal'"),
    ("t3_environment_id", "varchar(64) NULL"),
    ("t3_thread_id", "varchar(64) NULL"),
    ("t3_watch_ordinal", "integer NULL"),
    ("t3_watch_sequence", "integer NULL"),
    ("t3_outside_activity_at", "varchar NULL"),
    // A run's first authenticated MCP handshake and the bridge's folder
    // (`mcp_handshake.rs`). Internal: written and read by raw SQL only, never
    // part of the generated entity or the GraphQL contract.
    ("mcp_handshake_at", "varchar NULL"),
    ("mcp_handshake_cwd", "text NULL"),
    // Set when a ticket chat's first turn ended before its agent reached
    // Ticketry; while set the chat host re-checks on each poll
    // (`ticketry-chat-host` `first_turn_check.rs`). Internal: raw SQL only.
    ("t3_first_turn_pending_at", "varchar NULL"),
    // Set when a person closed a chat-hosted run: it leaves the
    // Conversations list and the ticket's Chat tab. Only `t3_thread` runs
    // carry it; outside activity in T3 Code clears it (CDN-3622).
    ("closed_at", "varchar NULL"),
    (
        "closed_by",
        "varchar NULL CHECK (closed_by IN ('person', 't3'))",
    ),
    ("reopened_at", "varchar NULL"),
];

/// How a copy or digest of `agent_runs` reads a column an older store may
/// lack. A store from before the chat host has only terminal runs, so an
/// absent `host` reads `'terminal'`, exactly what the reconciled column holds.
pub(crate) fn agent_run_source_expression(column: &str, installed: &BTreeSet<String>) -> String {
    if installed.contains(column) {
        format!("\"{column}\"")
    } else if column == "launch_model" && installed.contains("model") {
        "\"model\"".to_owned()
    } else if column == "launch_reasoning" && installed.contains("reasoning") {
        "\"reasoning\"".to_owned()
    } else if column == "launch_unattended" {
        "0".to_owned()
    } else if column == "host" {
        "'terminal'".to_owned()
    } else {
        "NULL".to_owned()
    }
}

pub(crate) async fn reconcile_agent_run_columns(
    database: &impl ConnectionTrait,
) -> Result<(), RunsPersistenceError> {
    let installed = columns(database, "agent_runs").await?;
    if installed.is_empty() {
        return Ok(());
    }
    for (column, definition) in AGENT_RUN_RECONCILED_COLUMNS {
        if !installed.contains(*column) {
            database
                .execute_unprepared(&format!(
                    "ALTER TABLE agent_runs ADD COLUMN {column} {definition};"
                ))
                .await
                .map_err(storage)?;
        }
    }
    super::run_host_reconciliation::reconcile(database).await
}

pub const ATTEMPT_BASE_COLUMNS: &[&str] = &[
    "id",
    "transition_id",
    "issue_id",
    "from_state_id",
    "to_state_id",
    "workflow_revision",
    "status",
    "agent",
    "agent_run_id",
    "error",
    "retry_of_id",
    "root_attempt_id",
    "created_at",
    "updated_at",
];

/// Columns this application adds to the adopted `automation_attempts` table
/// after the Django bridge has run. They are nullable and carry no history, so
/// they are reconciled additively on every adopted store rather than defining a
/// new ownership generation: an older database simply gains the column, and a
/// database that already has it is left alone.
pub(crate) const ATTEMPT_RECONCILED_COLUMNS: &[(&str, &str)] =
    &[("delivery_mode", "varchar(16) NULL")];

/// Bring an adopted `automation_attempts` table up to the column shape this
/// build reads. Safe to call on every startup and inside an adoption
/// transaction: it only adds columns that are missing.
pub(crate) async fn reconcile_attempt_columns(
    database: &impl ConnectionTrait,
) -> Result<(), RunsPersistenceError> {
    let installed = columns(database, "automation_attempts").await?;
    // A store that never provisioned the table has nothing to reconcile. It
    // will be created with the current column shape when it does arrive, so
    // reconciliation stays a no-op rather than a failed ALTER.
    if installed.is_empty() {
        return Ok(());
    }
    for (column, definition) in ATTEMPT_RECONCILED_COLUMNS {
        if installed.contains(*column) {
            continue;
        }
        database
            .execute_unprepared(&format!(
                "ALTER TABLE automation_attempts ADD COLUMN {column} {definition};"
            ))
            .await
            .map_err(storage)?;
    }
    Ok(())
}

pub async fn install(
    database: &sea_orm::DatabaseConnection,
    bridge_from: Option<&str>,
    stable_digest: &str,
) -> Result<(), RunsPersistenceError> {
    let transaction = database.begin().await.map_err(storage)?;
    bridge(&transaction, bridge_from).await?;
    reconcile_attempt_columns(&transaction).await?;
    reconcile_agent_run_columns(&transaction).await?;
    transaction
        .execute_unprepared(FOCUSED_SCHEMA)
        .await
        .map_err(storage)?;
    // The launch-effect table exists only now; its host column and trigger
    // are added the same way an upgraded store gains them.
    super::run_host_reconciliation::reconcile(&transaction).await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO ticketry_runs_adoption (singleton, version, source_leaf, stable_digest) VALUES (1, ?, ?, ?)",
            [
                VERSION.into(),
                bridge_from.unwrap_or(CURRENT_DJANGO_LEAF).into(),
                stable_digest.into(),
            ],
        ))
        .await
        .map_err(storage)?;
    transaction.commit().await.map_err(storage)?;
    Ok(())
}

pub async fn upgrade_v1(
    database: &sea_orm::DatabaseConnection,
) -> Result<(), RunsPersistenceError> {
    let transaction = database.begin().await.map_err(storage)?;
    rebuild_premerge_agent_runs(&transaction).await?;
    reconcile_attempt_columns(&transaction).await?;
    reconcile_agent_run_columns(&transaction).await?;
    transaction
        .execute_unprepared(
            "CREATE TABLE ticketry_runs_adoption__v2 (\n\
                 singleton integer PRIMARY KEY CHECK (singleton = 1),\n\
                 version integer NOT NULL CHECK (version = 2),\n\
                 source_leaf varchar(255) NOT NULL,\n\
                 stable_digest char(64) NOT NULL,\n\
                 adopted_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP\n\
             );\n\
             INSERT INTO ticketry_runs_adoption__v2\n\
                 (singleton, version, source_leaf, stable_digest, adopted_at)\n\
             SELECT singleton, 2, source_leaf, stable_digest, adopted_at\n\
             FROM ticketry_runs_adoption;\n\
             DROP TABLE ticketry_runs_adoption;\n\
             ALTER TABLE ticketry_runs_adoption__v2 RENAME TO ticketry_runs_adoption;",
        )
        .await
        .map_err(storage)?;
    transaction.commit().await.map_err(storage)?;
    Ok(())
}

async fn bridge(
    transaction: &sea_orm::DatabaseTransaction,
    source_leaf: Option<&str>,
) -> Result<(), RunsPersistenceError> {
    let Some(source_leaf) = source_leaf else {
        return Ok(());
    };
    if source_leaf == FINAL_DJANGO_LEAF {
        return Ok(());
    }
    if matches!(
        source_leaf,
        LEGACY_TERMINAL_DJANGO_LEAF | MERGED_DJANGO_LEAF
    ) {
        rebuild_premerge_agent_runs(transaction).await?;
        return Ok(());
    }
    let source_number = migration_number(source_leaf)?;
    if source_number < 9 {
        transaction
            .execute_unprepared(
                "ALTER TABLE automation_attempts ADD COLUMN error_details text NULL;\n\
                 ALTER TABLE automation_attempts ADD COLUMN retryable bool NOT NULL DEFAULT 1;",
            )
            .await
            .map_err(storage)?;
    }
    if source_number < 10 {
        transaction.execute_unprepared(
            "UPDATE automation_attempts SET retryable=1 WHERE status='failed' AND retryable=0 AND (error LIKE 'required_skill_unavailable:%' OR json_extract(error_details, '$.code')='required_skill_unavailable')",
        ).await.map_err(storage)?;
    }
    if source_number < 11 {
        transaction
            .execute_unprepared(
                "ALTER TABLE automation_attempts ADD COLUMN dismissed_at datetime NULL;\n\
                 UPDATE automation_attempts SET dismissed_at=CURRENT_TIMESTAMP WHERE status='failed' AND dismissed_at IS NULL;",
            )
            .await
            .map_err(storage)?;
    }
    rebuild_premerge_agent_runs(transaction).await?;
    for migration in DJANGO_MIGRATIONS.iter().skip(source_number as usize) {
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO django_migrations (app, name, applied) VALUES ('runs', ?, CURRENT_TIMESTAMP)",
                [(*migration).into()],
            ))
            .await
            .map_err(storage)?;
    }
    for migration in [
        "0013_agentrun_optional_agent",
        "0014_agentrun_launch_metadata",
        MERGED_DJANGO_LEAF,
    ] {
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO django_migrations (app, name, applied) VALUES ('runs', ?, CURRENT_TIMESTAMP)",
                [migration.into()],
            ))
            .await
            .map_err(storage)?;
    }
    Ok(())
}

async fn rebuild_premerge_agent_runs(
    transaction: &sea_orm::DatabaseTransaction,
) -> Result<(), RunsPersistenceError> {
    let installed = columns(transaction, "agent_runs").await?;
    let select = AGENT_RUN_COLUMNS
        .iter()
        .map(|column| agent_run_source_expression(column, &installed))
        .collect::<Vec<_>>()
        .join(", ");
    transaction
        .execute_unprepared(AGENT_RUN_SCHEMA)
        .await
        .map_err(storage)?;
    transaction
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs__rust SELECT {select} FROM agent_runs;\n\
             DROP TABLE agent_runs;\n\
             ALTER TABLE agent_runs__rust RENAME TO agent_runs;\n\
             CREATE INDEX agent_runs_issue_id_f02b0ea6 ON agent_runs(issue_id);\n\
             CREATE INDEX idx_agent_runs_issue_started ON agent_runs(issue_id, started_at DESC);"
        ))
        .await
        .map_err(storage)?;
    Ok(())
}

fn migration_number(leaf: &str) -> Result<i32, RunsPersistenceError> {
    leaf.get(..4)
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| (8..=13).contains(value))
        .ok_or_else(|| {
            RunsPersistenceError::new(
                RunsPersistenceErrorCode::IncompatibleSchema,
                format!("unknown Runs migration leaf '{leaf}'"),
            )
        })
}

pub async fn columns(
    database: &impl ConnectionTrait,
    table: &str,
) -> Result<BTreeSet<String>, RunsPersistenceError> {
    let rows = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("PRAGMA table_info('{table}')"),
        ))
        .await
        .map_err(storage)?;
    rows.into_iter()
        .map(|row| row.try_get::<String>("", "name").map_err(storage))
        .collect()
}

pub const DJANGO_MIGRATIONS: [&str; 13] = [
    "0001_initial",
    "0002_agentrun_resumed_from",
    "0003_drop_orchestrator_tables",
    "0004_automationattempt",
    "0005_automationattempt_retry",
    "0006_agentrun_scope",
    "0007_backfill_terminal_lifecycle_state",
    "0008_agentrun_issue",
    "0009_automationattempt_launch_rejection",
    "0010_make_required_skill_failures_retryable",
    "0011_dismiss_historical_automation_failures",
    "0012_remove_legacy_agentrun_run_kind",
    "0013_agentrun_launch_configuration_snapshot",
];

pub(crate) const FOCUSED_SCHEMA: &str = r#"
CREATE TABLE ticketry_runs_adoption (
    singleton integer PRIMARY KEY CHECK (singleton = 1),
    version integer NOT NULL CHECK (version = 2),
    source_leaf varchar(255) NOT NULL,
    stable_digest char(64) NOT NULL,
    adopted_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE runs_status_events (
    cursor integer PRIMARY KEY AUTOINCREMENT,
    event_id char(32) NOT NULL UNIQUE,
    project_id char(32) NOT NULL,
    event_kind varchar(64) NOT NULL,
    payload_version integer NOT NULL CHECK (payload_version > 0),
    subject_kind varchar(64) NOT NULL,
    subject_id varchar(255) NOT NULL,
    agent_run_id varchar(255) NULL,
    automation_attempt_id char(32) NULL,
    work_item_id char(32) NULL,
    payload text NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
    committed_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_runs_status_events_project_cursor
    ON runs_status_events(project_id, cursor);
-- Compaction asks one project for its oldest retained rows, so the age
-- protection is an indexed lookup rather than a scan of the global cursor space.
CREATE INDEX idx_runs_status_events_project_committed
    ON runs_status_events(project_id, committed_at);
CREATE INDEX idx_runs_status_events_subject
    ON runs_status_events(subject_kind, subject_id, cursor);
CREATE TRIGGER runs_status_events_immutable
    BEFORE UPDATE ON runs_status_events BEGIN
        SELECT RAISE(ABORT, 'status events are immutable');
    END;
CREATE TABLE runs_project_compaction_watermarks (
    project_id char(32) PRIMARY KEY,
    compacted_through_cursor integer NOT NULL CHECK (compacted_through_cursor >= 0),
    updated_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP
);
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
CREATE INDEX idx_runs_launch_effects_reconcile
    ON runs_launch_effects(state, lease_expires_at, created_at, effect_id);
-- The runs_launch_effect_intent_immutable trigger and the host column are
-- owned by run_host_reconciliation, so fresh and upgraded stores share them.
"#;

const AGENT_RUN_SCHEMA: &str = r#"
CREATE TABLE agent_runs__rust (
    id varchar NOT NULL PRIMARY KEY,
    issue_id char(32) NOT NULL REFERENCES worktracker_issue(id) DEFERRABLE INITIALLY DEFERRED,
    ticket_seq integer NULL,
    agent varchar NULL,
    status varchar NOT NULL,
    started_at varchar NOT NULL,
    ended_at varchar NULL,
    exit_code integer NULL,
    error varchar NULL,
    cwd varchar NULL,
    provider_session_id varchar NULL,
    lifecycle_state varchar NULL,
    lifecycle_updated_at varchar NULL,
    design_dir varchar NULL,
    resumed_from varchar NULL,
    scope varchar NOT NULL,
    launch_state varchar NULL,
    launch_model varchar NULL,
    initial_prompt text NULL,
    launch_reasoning varchar NULL,
    launch_unattended bool NOT NULL DEFAULT 0,
    attention_reason text NULL,
    conversation_title text NULL,
    stage_skill_availability text NULL,
    host varchar(16) NOT NULL DEFAULT 'terminal',
    t3_environment_id varchar(64) NULL,
    t3_thread_id varchar(64) NULL,
    t3_watch_ordinal integer NULL,
    t3_watch_sequence integer NULL,
    t3_outside_activity_at varchar NULL,
    mcp_handshake_at varchar NULL,
    mcp_handshake_cwd text NULL,
    t3_first_turn_pending_at varchar NULL,
    closed_at varchar NULL,
    closed_by varchar NULL CHECK (closed_by IN ('person', 't3')),
    reopened_at varchar NULL
);
"#;

fn storage(source: sea_orm::DbErr) -> RunsPersistenceError {
    RunsPersistenceError::storage("Runs schema operation failed", source)
}

#[cfg(test)]
mod tests {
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
                "SELECT closed_at, closed_by, reopened_at FROM agent_runs".to_owned(),
            ))
            .await
            .unwrap()
            .unwrap();
        for column in ["closed_at", "closed_by", "reopened_at"] {
            assert_eq!(row.try_get::<Option<String>>("", column).unwrap(), None);
        }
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
        database.execute_unprepared(
            "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT, provider_session_id TEXT);
             INSERT INTO agent_runs VALUES ('run-1', 'running', 'thread-1');"
        ).await.unwrap();
        reconcile_agent_run_columns(&database).await.unwrap();
        let row = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT id, status, provider_session_id, conversation_title FROM agent_runs"
                    .to_owned(),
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
                "SELECT version, adopted_at FROM ticketry_runs_adoption WHERE singleton=1"
                    .to_owned(),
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
}

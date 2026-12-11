//! Fail-closed WorkTracker adoption and recovery evidence.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::ownership_manifest::{owned_tables, SchemaGeneration, CURRENT_DJANGO_LEAF, VERSION};

const SNAPSHOT_GENERATIONS: usize = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceClassification {
    DjangoCurrent,
    RustOwned,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AdoptionEvidence {
    pub version: i32,
    pub source: SourceClassification,
    pub snapshot_path: Option<PathBuf>,
    pub snapshot_sha256: Option<String>,
    pub stable_digest: String,
    pub restoration_verified: bool,
}

#[derive(Debug)]
pub struct AdoptionError(String);

impl AdoptionError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for AdoptionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for AdoptionError {}

/// Validate and adopt for startup without hashing unchanged history on reopen.
pub async fn ensure_adopted(data_directory: &Path) -> Result<(), AdoptionError> {
    adopt_inner(data_directory, false).await.map(drop)
}

pub async fn adopt(data_directory: &Path) -> Result<AdoptionEvidence, AdoptionError> {
    Ok(adopt_inner(data_directory, true)
        .await?
        .expect("adoption evidence requested"))
}

async fn adopt_inner(
    data_directory: &Path,
    capture_evidence: bool,
) -> Result<Option<AdoptionEvidence>, AdoptionError> {
    reject_postgresql(data_directory)?;
    let database_path = data_directory.join("state.db");
    reject_unsafe_path(data_directory, &database_path)?;
    if !database_path.is_file() {
        return Err(AdoptionError::new(
            "WorkTracker adoption requires a provisioned SQLite state.db; PostgreSQL and unknown empty inputs are not mutated.",
        ));
    }

    let database = connect(&database_path, false).await?;
    let source = classify(&database).await?;
    // The installation preflight already integrity-checked this file during
    // the same launch; a Rust-owned reopen does not repeat it.
    if capture_evidence || source != SourceClassification::RustOwned {
        integrity(&database).await?;
    }
    let generation = schema_generation(&database).await?;
    validate_manifest(&database, generation).await?;
    if source == SourceClassification::RustOwned {
        super::number_reserves::repair_joined_project_counters(&database)
            .await
            .map_err(sqlite_error)?;
    }
    validate_semantics(&database).await?;
    // Reopening retains validation and schema repair, but needs no migration digest.
    if !capture_evidence && source == SourceClassification::RustOwned {
        database.close().await.map_err(sqlite_error)?;
        return Ok(None);
    }
    let before = stable_digest(&database, generation).await?;

    if source == SourceClassification::RustOwned {
        return Ok(Some(AdoptionEvidence {
            version: VERSION,
            source,
            snapshot_path: None,
            snapshot_sha256: None,
            stable_digest: before,
            restoration_verified: true,
        }));
    }

    checkpoint(&database).await?;
    database.close().await.map_err(sqlite_error)?;
    let snapshot_path = rotate_snapshot(data_directory, &database_path)?;
    let snapshot_sha256 = file_sha256(&snapshot_path)?;
    let snapshot = connect(&snapshot_path, true).await?;
    integrity(&snapshot).await?;
    validate_manifest(&snapshot, generation).await?;
    let snapshot_digest = stable_digest(&snapshot, generation).await?;
    snapshot.close().await.map_err(sqlite_error)?;
    if snapshot_digest != before {
        return Err(AdoptionError::new(
            "verified snapshot digest does not match the classified source",
        ));
    }
    prove_restoration(data_directory, &snapshot_path, generation, &before).await?;

    let writable = connect(&database_path, false).await?;
    super::transition_occurrences::ensure_schema(&writable)
        .await
        .map_err(sqlite_error)?;
    install_ledger(&writable, &snapshot_path, &snapshot_sha256, &before).await?;
    validate_manifest(&writable, generation).await?;
    validate_semantics(&writable).await?;
    let after = stable_digest(&writable, generation).await?;
    if after != before {
        return Err(AdoptionError::new("post-adoption stable digest changed"));
    }
    writable.close().await.map_err(sqlite_error)?;

    let evidence = AdoptionEvidence {
        version: VERSION,
        source,
        snapshot_path: Some(snapshot_path),
        snapshot_sha256: Some(snapshot_sha256),
        stable_digest: before,
        restoration_verified: true,
    };
    write_evidence(data_directory, &evidence)?;
    Ok(Some(evidence))
}

fn reject_postgresql(data_directory: &Path) -> Result<(), AdoptionError> {
    let marker = data_directory.join("database-url");
    let enabled_marker = data_directory.join("database-url.enabled");
    if enabled_marker.is_file() && marker.is_file() {
        let value = fs::read_to_string(&marker).map_err(io_error)?;
        if value.trim_start().starts_with("postgres") {
            return Err(AdoptionError::new(
                "This release adopts WorkTracker only from SQLite; PostgreSQL is left untouched and requires an acceptance-tested import.",
            ));
        }
    }
    Ok(())
}

fn reject_unsafe_path(data_directory: &Path, database: &Path) -> Result<(), AdoptionError> {
    if fs::symlink_metadata(data_directory)
        .map_err(io_error)?
        .file_type()
        .is_symlink()
    {
        return Err(AdoptionError::new(
            "WorkTracker adoption refuses a symlinked data directory",
        ));
    }
    if fs::symlink_metadata(database)
        .map_err(io_error)?
        .file_type()
        .is_symlink()
    {
        return Err(AdoptionError::new(
            "WorkTracker adoption refuses a symlinked state.db",
        ));
    }
    Ok(())
}

async fn connect(path: &Path, read_only: bool) -> Result<DatabaseConnection, AdoptionError> {
    let owned = path.to_owned();
    let mut options = ConnectOptions::new(if read_only {
        "sqlite:state.db?mode=ro"
    } else {
        "sqlite:state.db?mode=rw"
    });
    options
        .max_connections(1)
        .min_connections(1)
        .sqlx_logging(cfg!(debug_assertions))
        .map_sqlx_sqlite_opts(move |options| {
            options
                .filename(owned.clone())
                .create_if_missing(false)
                .read_only(read_only)
                .busy_timeout(Duration::from_secs(5))
                .pragma("foreign_keys", "ON")
        });
    Database::connect(options).await.map_err(sqlite_error)
}

async fn integrity(database: &DatabaseConnection) -> Result<(), AdoptionError> {
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA integrity_check".to_owned(),
        ))
        .await
        .map_err(sqlite_error)?
        .ok_or_else(|| AdoptionError::new("SQLite integrity check returned no result"))?;
    let result = row
        .try_get::<String>("", "integrity_check")
        .map_err(sqlite_error)?;
    if result != "ok" {
        return Err(AdoptionError::new(format!(
            "SQLite integrity check failed: {result}"
        )));
    }
    let violations = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA foreign_key_check".to_owned(),
        ))
        .await
        .map_err(sqlite_error)?;
    if !violations.is_empty() {
        return Err(AdoptionError::new(format!(
            "SQLite foreign-key check found {} violation(s)",
            violations.len()
        )));
    }
    Ok(())
}

async fn classify(database: &DatabaseConnection) -> Result<SourceClassification, AdoptionError> {
    if table_exists(database, "ticketry_worktracker_adoption").await? {
        let row = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT version FROM ticketry_worktracker_adoption WHERE singleton = 1".to_owned(),
            ))
            .await
            .map_err(sqlite_error)?
            .ok_or_else(|| AdoptionError::new("Rust ownership ledger is incomplete"))?;
        let version = row.try_get::<i32>("", "version").map_err(sqlite_error)?;
        if version != VERSION {
            return Err(AdoptionError::new(format!(
                "unknown Rust WorkTracker ownership version {version}"
            )));
        }
        return Ok(SourceClassification::RustOwned);
    }
    let rows = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT name FROM django_migrations WHERE app = 'worktracker' ORDER BY name".to_owned(),
        ))
        .await
        .map_err(sqlite_error)?;
    let migrations = rows
        .into_iter()
        .map(|row| row.try_get::<String>("", "name").map_err(sqlite_error))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if migrations.contains(CURRENT_DJANGO_LEAF) {
        Ok(SourceClassification::DjangoCurrent)
    } else {
        Err(AdoptionError::new("unknown or historical WorkTracker schema; no named bridge matches this migration history"))
    }
}

/// Which ownership-closure shape this installation is in.
///
/// The project-onboarding migration's ledger is the durable record that the
/// Workspace table is gone, and the migration commits atomically, so its
/// presence answers the question exactly.
async fn schema_generation(
    database: &DatabaseConnection,
) -> Result<SchemaGeneration, AdoptionError> {
    let project_only =
        table_exists(database, super::project_onboarding_migration::LEDGER_TABLE).await?;
    let workspace_tab_order =
        table_exists(database, super::workspace_tab_order_migration::LEDGER_TABLE).await?;
    let module_presentation =
        table_exists(database, super::module_presentation_migration::LEDGER_TABLE).await?;
    match (project_only, workspace_tab_order, module_presentation) {
        (false, false, false) => Ok(SchemaGeneration::WorkspaceOwned),
        (false, true, false) => Ok(SchemaGeneration::WorkspaceOwnedWithTabOrder),
        (false, true, true) => {
            Ok(SchemaGeneration::WorkspaceOwnedWithTabOrderAndModulePresentation)
        }
        (true, false, false) => Ok(SchemaGeneration::ProjectOnly),
        (true, true, false) => Ok(SchemaGeneration::ProjectOnlyWithTabOrder),
        (true, true, true) => Ok(SchemaGeneration::ProjectOnlyWithTabOrderAndModulePresentation),
        _ => Err(AdoptionError::new(
            "module-presentation migration ledger exists without workspace-tab ordering",
        )),
    }
}

async fn validate_manifest(
    database: &DatabaseConnection,
    generation: SchemaGeneration,
) -> Result<(), AdoptionError> {
    for (table, expected) in effective_owned_tables(database, generation).await? {
        let query = format!("PRAGMA table_info('{table}')");
        let rows = database
            .query_all_raw(Statement::from_string(DbBackend::Sqlite, query))
            .await
            .map_err(sqlite_error)?;
        let actual = rows
            .into_iter()
            .map(|row| row.try_get::<String>("", "name").map_err(sqlite_error))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let expected = expected
            .iter()
            .map(|column| (*column).to_owned())
            .collect::<BTreeSet<_>>();
        if actual != expected {
            return Err(AdoptionError::new(format!(
                "unknown schema for {table}: expected {expected:?}, observed {actual:?}"
            )));
        }
    }
    Ok(())
}

async fn validate_semantics(database: &DatabaseConnection) -> Result<(), AdoptionError> {
    let mut checks = vec![
        ("project sequence counters", "SELECT COUNT(*) AS count FROM worktracker_project p WHERE p.seq_counter < COALESCE((SELECT MAX(CASE WHEN typeof(i.sequence_id)='integer' THEN i.sequence_id WHEN length(substr(i.sequence_id, instr(i.sequence_id, ':') + 1)) < 6 THEN CAST(substr(i.sequence_id, instr(i.sequence_id, ':') + 1) AS INTEGER) END) FROM worktracker_issue i WHERE i.project_id = p.id), 0)"),
        ("cross-project issue catalogues", "SELECT COUNT(*) AS count FROM worktracker_issue i JOIN worktracker_issuetype t ON t.id=i.issue_type_id WHERE i.project_id<>t.project_id"),
        ("cross-project issue states", "SELECT COUNT(*) AS count FROM worktracker_issue i JOIN worktracker_state s ON s.id=i.state_id WHERE i.project_id<>s.project_id"),
        ("cross-project parents", "SELECT COUNT(*) AS count FROM worktracker_issue i JOIN worktracker_issue p ON p.id=i.parent_id WHERE i.project_id<>p.project_id OR i.id=p.id"),
        ("cross-project modules", "SELECT COUNT(*) AS count FROM worktracker_issue i JOIN worktracker_issue m ON m.id=i.module_id WHERE i.project_id<>m.project_id OR m.type<>'module'"),
        ("invalid blocker endpoints", "SELECT COUNT(*) AS count FROM worktracker_issue_blocked_by b JOIN worktracker_issue a ON a.id=b.from_issue_id JOIN worktracker_issue z ON z.id=b.to_issue_id WHERE a.project_id<>z.project_id OR a.id=z.id"),
    ];
    if table_exists(database, super::tag_migration::LEDGER_TABLE).await? {
        checks.push(("cross-project issue tags", "SELECT COUNT(*) AS count FROM worktracker_issue_labels il JOIN worktracker_issue i ON i.id=il.issue_id JOIN worktracker_label l ON l.id=il.label_id WHERE i.project_id<>l.project_id"));
    }
    for (label, query) in checks {
        let row = database
            .query_one_raw(Statement::from_string(DbBackend::Sqlite, query.to_owned()))
            .await
            .map_err(sqlite_error)?
            .ok_or_else(|| {
                AdoptionError::new(format!("semantic check returned no row: {label}"))
            })?;
        let count = row.try_get::<i64>("", "count").map_err(sqlite_error)?;
        if count != 0 {
            return Err(AdoptionError::new(format!(
                "semantic preflight rejected {count} {label}"
            )));
        }
    }
    Ok(())
}

async fn stable_digest(
    database: &DatabaseConnection,
    generation: SchemaGeneration,
) -> Result<String, AdoptionError> {
    let mut hasher = Sha256::new();
    for (table, columns) in effective_owned_tables(database, generation).await? {
        hasher.update(table.as_bytes());
        let quoted = columns
            .iter()
            .map(|column| format!("quote(\"{column}\")"))
            .collect::<Vec<_>>()
            .join(" || '|' || ");
        let order = if columns.contains(&"id") {
            "id"
        } else {
            columns[0]
        };
        let query = format!("SELECT {quoted} AS stable_row FROM {table} ORDER BY \"{order}\"");
        let rows = database
            .query_all_raw(Statement::from_string(DbBackend::Sqlite, query))
            .await
            .map_err(sqlite_error)?;
        for row in rows {
            hasher.update(
                row.try_get::<String>("", "stable_row")
                    .map_err(sqlite_error)?
                    .as_bytes(),
            );
            hasher.update(b"\n");
        }
    }
    Ok(hex_digest(hasher.finalize().as_slice()))
}

/// First-launch ownership transfer precedes the final migration chain. Once
/// that chain has committed, its ledgers make migrated columns part of the
/// exact Work Management shape accepted on every later launch. Recognising
/// the workflow-handoff ledger also lets this build reopen data written by a
/// release that added the inert-by-default transition column.
async fn effective_owned_tables(
    database: &DatabaseConnection,
    generation: SchemaGeneration,
) -> Result<Vec<(&'static str, Vec<&'static str>)>, AdoptionError> {
    let entry_skill_installed = table_exists(
        database,
        super::launch_binding_entry_skill_migration::LEDGER_TABLE,
    )
    .await?;
    let pipeline_installed = table_exists(
        database,
        super::launch_binding_pipeline_migration::LEDGER_TABLE,
    )
    .await?;
    let profile_installed = table_exists(
        database,
        super::launch_binding_profile_migration::LEDGER_TABLE,
    )
    .await?;
    let stage_skills_installed = table_exists(
        database,
        super::launch_binding_stage_skills_migration::LEDGER_TABLE,
    )
    .await?;
    let workflow_handoff_installed =
        table_exists(database, super::workflow_handoff_migration::LEDGER_TABLE).await?;
    let tags_installed = table_exists(database, super::tag_migration::LEDGER_TABLE).await?;
    let sprints_installed = table_exists(database, super::sprint_migration::LEDGER_TABLE).await?;
    let sprint_rank_installed =
        table_exists(database, super::sprint_rank_migration::LEDGER_TABLE).await?;
    let attachment_digest_installed =
        table_exists(database, "ticketry_attachment_digest_migration").await?;
    // The board replication migration adds only these private UUID columns;
    // the local integer identities and their GraphQL contracts are unchanged.
    let board_identity_installed =
        table_exists(database, "board_sync_relation_identity_schema").await?;
    let mut tables = owned_tables(generation)
        .into_iter()
        .map(|(table, columns)| {
            let mut columns = columns.to_vec();
            if table == "worktracker_attachment" && attachment_digest_installed {
                columns.push("content_digest");
            }
            if table == "worktracker_launchbinding"
                && entry_skill_installed
                && !stage_skills_installed
            {
                columns.push("entry_skill");
            }
            if table == "worktracker_launchbinding" && pipeline_installed {
                columns.push("pipeline");
            }
            if table == "worktracker_launchbinding" && profile_installed {
                columns.push("profile");
            }
            if table == "worktracker_launchbinding" && stage_skills_installed {
                columns.push("stage_skills");
            }
            if table == "worktracker_issuetypetransition" && workflow_handoff_installed {
                columns.push("handoff");
            }
            if board_identity_installed
                && matches!(
                    table,
                    "worktracker_issuetypetransition" | "worktracker_launchbinding"
                )
            {
                columns.push("board_sync_id");
            }
            if table == "worktracker_issue" && sprints_installed {
                columns.push("sprint_id");
            }
            (table, columns)
        })
        .collect::<Vec<_>>();
    if tags_installed {
        for (table, columns) in [
            super::ownership_manifest::LABEL,
            super::ownership_manifest::ISSUE_LABEL,
        ] {
            tables.push((table, columns.to_vec()));
        }
    }
    if sprints_installed {
        for (table, columns) in [
            super::ownership_manifest::SPRINT,
            super::ownership_manifest::SPRINT_GOAL,
            super::ownership_manifest::SPRINT_SUGGESTION,
        ] {
            let mut columns = columns.to_vec();
            if table == super::ownership_manifest::SPRINT.0 && sprint_rank_installed {
                columns.push("rank");
            }
            tables.push((table, columns));
        }
    }
    Ok(tables)
}

async fn checkpoint(database: &DatabaseConnection) -> Result<(), AdoptionError> {
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA wal_checkpoint(TRUNCATE)".to_owned(),
        ))
        .await
        .map_err(sqlite_error)?
        .ok_or_else(|| AdoptionError::new("WAL checkpoint returned no result"))?;
    let busy = row.try_get_by_index::<i64>(0).map_err(sqlite_error)?;
    let log = row.try_get_by_index::<i64>(1).map_err(sqlite_error)?;
    let checkpointed = row.try_get_by_index::<i64>(2).map_err(sqlite_error)?;
    if busy != 0 || log != checkpointed {
        return Err(AdoptionError::new(format!(
            "WAL checkpoint remained busy (busy={busy}, log={log}, checkpointed={checkpointed})"
        )));
    }
    Ok(())
}

fn rotate_snapshot(data_directory: &Path, database: &Path) -> Result<PathBuf, AdoptionError> {
    let temporary = data_directory.join(format!(
        ".state.db.pre-rust-worktracker.{}.tmp",
        uuid::Uuid::new_v4()
    ));
    let mut source = File::open(database).map_err(io_error)?;
    let mut destination = private_file(&temporary)?;
    std::io::copy(&mut source, &mut destination).map_err(io_error)?;
    destination.sync_all().map_err(io_error)?;
    for generation in (1..SNAPSHOT_GENERATIONS).rev() {
        let from = snapshot_path(data_directory, generation);
        let to = snapshot_path(data_directory, generation + 1);
        if from.exists() {
            fs::rename(from, to).map_err(io_error)?;
        }
    }
    let first = snapshot_path(data_directory, 1);
    fs::rename(&temporary, &first).map_err(io_error)?;
    File::open(data_directory)
        .and_then(|directory| directory.sync_all())
        .map_err(io_error)?;
    Ok(first)
}

async fn prove_restoration(
    data_directory: &Path,
    snapshot: &Path,
    generation: SchemaGeneration,
    expected: &str,
) -> Result<(), AdoptionError> {
    let candidate = data_directory.join(format!(
        ".state.db.restore-proof.{}.tmp",
        uuid::Uuid::new_v4()
    ));
    fs::copy(snapshot, &candidate).map_err(io_error)?;
    let result = async {
        let database = connect(&candidate, true).await?;
        integrity(&database).await?;
        let digest = stable_digest(&database, generation).await?;
        database.close().await.map_err(sqlite_error)?;
        if digest != expected {
            return Err(AdoptionError::new(
                "snapshot restoration proof changed the stable digest",
            ));
        }
        Ok(())
    }
    .await;
    let _ = fs::remove_file(candidate);
    result
}

async fn install_ledger(
    database: &DatabaseConnection,
    snapshot: &Path,
    hash: &str,
    digest: &str,
) -> Result<(), AdoptionError> {
    database.execute_unprepared("CREATE TABLE ticketry_worktracker_adoption (singleton integer PRIMARY KEY CHECK (singleton = 1), version integer NOT NULL, source_class varchar(32) NOT NULL, source_digest char(64) NOT NULL, snapshot_path text NOT NULL, snapshot_sha256 char(64) NOT NULL, adopted_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP, write_enabled_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP)").await.map_err(sqlite_error)?;
    database.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite, "INSERT INTO ticketry_worktracker_adoption (singleton, version, source_class, source_digest, snapshot_path, snapshot_sha256) VALUES (1, ?, 'django-current', ?, ?, ?)", [VERSION.into(), digest.into(), snapshot.display().to_string().into(), hash.into()])).await.map_err(sqlite_error)?;
    Ok(())
}

fn write_evidence(data_directory: &Path, evidence: &AdoptionEvidence) -> Result<(), AdoptionError> {
    let path = data_directory.join("worktracker-cutover.json");
    let temporary =
        data_directory.join(format!(".worktracker-cutover.{}.tmp", uuid::Uuid::new_v4()));
    let mut file = private_file(&temporary)?;
    let bytes = serde_json::to_vec_pretty(evidence).map_err(|error| {
        AdoptionError::new(format!("could not encode adoption evidence: {error}"))
    })?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(io_error)?;
    fs::rename(temporary, path).map_err(io_error)
}

async fn table_exists(database: &DatabaseConnection, table: &str) -> Result<bool, AdoptionError> {
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM sqlite_master WHERE type='table' AND name=?",
            [table.into()],
        ))
        .await
        .map_err(sqlite_error)?
        .ok_or_else(|| AdoptionError::new("schema inspection returned no row"))?;
    Ok(row.try_get::<i64>("", "count").map_err(sqlite_error)? == 1)
}

fn snapshot_path(data_directory: &Path, generation: usize) -> PathBuf {
    data_directory.join(format!("state.db.pre-rust-worktracker.{generation}"))
}

fn private_file(path: &Path) -> Result<File, AdoptionError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(io_error)
}

fn file_sha256(path: &Path) -> Result<String, AdoptionError> {
    let mut file = File::open(path).map_err(io_error)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(io_error)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_digest(hasher.finalize().as_slice()))
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn sqlite_error(error: impl std::fmt::Display) -> AdoptionError {
    AdoptionError::new(format!("WorkTracker adoption SQLite failure: {error}"))
}
fn io_error(error: std::io::Error) -> AdoptionError {
    AdoptionError::new(format!("WorkTracker adoption filesystem failure: {error}"))
}

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectionTrait, Database};

    use super::{effective_owned_tables, SchemaGeneration};
    use crate::work_management::tag_migration::LEDGER_TABLE as TAG_LEDGER_TABLE;
    use crate::work_management::workflow_handoff_migration::LEDGER_TABLE as WORKFLOW_HANDOFF_LEDGER_TABLE;

    #[tokio::test]
    async fn workflow_handoff_column_is_expected_only_when_its_ledger_exists() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        let before = effective_owned_tables(&database, SchemaGeneration::ProjectOnly)
            .await
            .unwrap();
        assert!(!transition_columns(&before).contains(&"handoff"));

        database
            .execute_unprepared(&format!(
                "CREATE TABLE {WORKFLOW_HANDOFF_LEDGER_TABLE} (singleton INTEGER PRIMARY KEY)"
            ))
            .await
            .unwrap();

        let after = effective_owned_tables(&database, SchemaGeneration::ProjectOnly)
            .await
            .unwrap();
        assert!(transition_columns(&after).contains(&"handoff"));
    }

    #[tokio::test]
    async fn tag_tables_are_owned_only_after_the_tag_migration() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        let before = effective_owned_tables(&database, SchemaGeneration::ProjectOnly)
            .await
            .unwrap();
        assert!(!before
            .iter()
            .any(|(table, _)| *table == "worktracker_label"));

        database
            .execute_unprepared(&format!(
                "CREATE TABLE {TAG_LEDGER_TABLE} (singleton INTEGER PRIMARY KEY)"
            ))
            .await
            .unwrap();

        let after = effective_owned_tables(&database, SchemaGeneration::ProjectOnly)
            .await
            .unwrap();
        assert!(after.iter().any(|(table, columns)| {
            *table == "worktracker_label" && columns == &["id", "project_id", "name", "color"]
        }));
        assert!(after.iter().any(|(table, columns)| {
            *table == "worktracker_issue_labels" && columns == &["id", "issue_id", "label_id"]
        }));
    }

    fn transition_columns<'a>(
        tables: &'a [(&'static str, Vec<&'static str>)],
    ) -> &'a [&'static str] {
        tables
            .iter()
            .find(|(table, _)| *table == "worktracker_issuetypetransition")
            .map(|(_, columns)| columns.as_slice())
            .unwrap()
    }
}

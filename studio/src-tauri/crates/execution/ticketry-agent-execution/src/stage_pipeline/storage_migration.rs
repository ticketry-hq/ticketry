//! Additive durable execution evidence. No public mutator writes these tables.
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

pub const PIPELINE_MIGRATION_ID: &str = "0067_stage_pipeline_runs";
pub const MERGE_MIGRATION_ID: &str = "0068_stage_pipeline_merge";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let txn = database.begin().await?;
    txn.execute_unprepared("CREATE TABLE IF NOT EXISTS ticketry_stage_pipeline_migrations (migration_id TEXT PRIMARY KEY NOT NULL)").await?;
    for (id, sql) in [
        (PIPELINE_MIGRATION_ID, PIPELINE_SQL),
        (MERGE_MIGRATION_ID, MERGE_SQL),
        (
            super::recovery_migration::RECOVERY_MIGRATION_ID,
            super::recovery_migration::SQL,
        ),
    ] {
        let applied = txn
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM ticketry_stage_pipeline_migrations WHERE migration_id=?",
                [id.into()],
            ))
            .await?
            .is_some();
        if !applied {
            txn.execute_unprepared(sql).await?;
            txn.execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO ticketry_stage_pipeline_migrations(migration_id) VALUES (?)",
                [id.into()],
            ))
            .await?;
        }
    }
    // Enforce the active owner even when reopening a schema with these ledgers.
    // SQLite partial uniqueness fences separate decisions/processes atomically.
    txn.execute_unprepared("CREATE UNIQUE INDEX IF NOT EXISTS stage_pipeline_runs_active_issue ON stage_pipeline_runs(issue_id) WHERE status IN ('running','held')").await?;
    txn.commit().await
}

const PIPELINE_SQL: &str = "
CREATE TABLE stage_pipeline_runs (
 id TEXT PRIMARY KEY NOT NULL, decision_id TEXT UNIQUE NOT NULL,
 issue_id TEXT NOT NULL, issue_type_id TEXT NOT NULL, state_id TEXT NOT NULL,
 workflow_revision INTEGER NOT NULL, agent_run_id TEXT NULL, worktree_id TEXT NULL,
 checkout_path TEXT NOT NULL, launch_configuration TEXT NOT NULL CHECK(json_valid(launch_configuration)),
 pipeline_snapshot TEXT NOT NULL CHECK(json_valid(pipeline_snapshot)), status TEXT NOT NULL,
 current_step_index INTEGER NOT NULL DEFAULT 0, held_reason TEXT NULL,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE INDEX stage_pipeline_runs_issue ON stage_pipeline_runs(issue_id,status);
CREATE TABLE stage_pipeline_step_attempts (
 id TEXT PRIMARY KEY NOT NULL, pipeline_run_id TEXT NOT NULL REFERENCES stage_pipeline_runs(id) ON DELETE CASCADE,
 step_id TEXT NOT NULL, step_index INTEGER NOT NULL, attempt_number INTEGER NOT NULL CHECK(attempt_number BETWEEN 1 AND 3),
 step_kind TEXT NOT NULL CHECK(step_kind IN ('agent','shell','merge')), purpose TEXT NOT NULL,
 status TEXT NOT NULL, agent_run_id TEXT NULL, delivery_marker TEXT NULL, exit_code INTEGER NULL,
 full_log_path TEXT NULL, agent_summary TEXT NULL, output TEXT NULL, failure_reason TEXT NULL,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
 UNIQUE(pipeline_run_id,step_index,attempt_number,purpose)
);";

const MERGE_SQL: &str = "
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN merge_phase TEXT NULL CHECK(merge_phase IN ('waiting_for_turn','rebasing','verifying','checking','integrating','integrated'));
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN requested_at TEXT NULL;
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN base_tip TEXT NULL;
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN integrated_range TEXT NULL;
CREATE TABLE merge_turns (
 id TEXT PRIMARY KEY NOT NULL, module_id TEXT NOT NULL, issue_id TEXT NOT NULL,
 worktree_id TEXT NOT NULL, agent_run_id TEXT NOT NULL,
 step_attempt_id TEXT UNIQUE NOT NULL REFERENCES stage_pipeline_step_attempts(id) ON DELETE CASCADE,
 requested_at TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('waiting','holding')),
 acquired_at TEXT NULL, lease_expires_at TEXT NULL,
 CHECK ((status='waiting' AND acquired_at IS NULL AND lease_expires_at IS NULL) OR
        (status='holding' AND acquired_at IS NOT NULL AND lease_expires_at IS NOT NULL))
);
CREATE UNIQUE INDEX merge_turns_module_holder ON merge_turns(module_id) WHERE status='holding';
CREATE INDEX merge_turns_fifo ON merge_turns(module_id,requested_at,id);";

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::Database;

    #[tokio::test]
    async fn schema_allows_one_active_pipeline_per_issue_across_distinct_decisions() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        install(&database).await.unwrap();
        let insert = |id: &str, decision: &str, status: &str| {
            format!("INSERT INTO stage_pipeline_runs (id,decision_id,issue_id,issue_type_id,state_id,workflow_revision,checkout_path,launch_configuration,pipeline_snapshot,status,created_at,updated_at) VALUES ('{id}','{decision}','issue','type','state',1,'/fixture','{{}}','{{}}','{status}','now','now')")
        };
        database
            .execute_unprepared(&insert("first", "decision-1", "running"))
            .await
            .unwrap();
        assert!(database
            .execute_unprepared(&insert("second", "decision-2", "held"))
            .await
            .is_err());
        database
            .execute_unprepared(
                "UPDATE stage_pipeline_runs SET status='succeeded' WHERE id='first'",
            )
            .await
            .unwrap();
        database
            .execute_unprepared(&insert("second", "decision-2", "held"))
            .await
            .unwrap();
        // Installing again retains both the historical row and the active owner.
        install(&database).await.unwrap();
        assert!(database
            .execute_unprepared(&insert("third", "decision-3", "running"))
            .await
            .is_err());
    }
}

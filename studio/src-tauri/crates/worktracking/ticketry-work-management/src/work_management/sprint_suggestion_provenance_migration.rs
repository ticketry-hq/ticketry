//! Keep a suggestion's source identity when the run exists on another Mac.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

pub const MIGRATION_ID: &str = "20261210-0074-sprint-suggestion-provenance";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    let local_run_reference = transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM pragma_foreign_key_list('worktracker_sprint_suggestion')
             WHERE \"from\" = 'run_id' AND \"table\" = 'agent_runs'",
        ))
        .await?
        .is_some();
    if local_run_reference {
        // SQLite cannot drop a foreign key in place. Keep the other constraints,
        // and retain cascade behavior when a local source run is deleted.
        transaction
            .execute_unprepared(
                "CREATE TABLE worktracker_sprint_suggestion_rebuild (
                    id char(32) NOT NULL PRIMARY KEY,
                    sprint_id char(32) NOT NULL REFERENCES worktracker_sprint(id) ON DELETE CASCADE,
                    goal_id char(32) NOT NULL REFERENCES worktracker_sprint_goal(id) ON DELETE CASCADE,
                    issue_id char(32) NULL REFERENCES worktracker_issue(id) ON DELETE CASCADE,
                    proposed_name varchar(255) NULL,
                    proposed_epic_id char(32) NULL REFERENCES worktracker_issue(id) ON DELETE SET NULL,
                    reason text NOT NULL,
                    status varchar(10) NOT NULL DEFAULT 'waiting'
                        CHECK (status IN ('waiting', 'accepted', 'dismissed')),
                    run_id char(32) NOT NULL,
                    created_at datetime NOT NULL,
                    CHECK (status != 'waiting' OR ((issue_id IS NULL) != (proposed_name IS NULL)))
                 );
                 INSERT INTO worktracker_sprint_suggestion_rebuild
                    (id, sprint_id, goal_id, issue_id, proposed_name, proposed_epic_id,
                     reason, status, run_id, created_at)
                 SELECT id, sprint_id, goal_id, issue_id, proposed_name, proposed_epic_id,
                        reason, status, run_id, created_at
                 FROM worktracker_sprint_suggestion;
                 DROP TABLE worktracker_sprint_suggestion;
                 ALTER TABLE worktracker_sprint_suggestion_rebuild
                    RENAME TO worktracker_sprint_suggestion;
                 CREATE INDEX worktracker_sprint_suggestion_status_idx
                    ON worktracker_sprint_suggestion(sprint_id, status);
                 CREATE INDEX worktracker_sprint_suggestion_source_run_idx
                    ON worktracker_sprint_suggestion(run_id);",
            )
            .await?;
    }
    // Every pass restores the cleanup trigger, not only the one that removes
    // the foreign key: a later rebuild of `agent_runs` can drop it, and an
    // already-migrated store would otherwise keep orphaned suggestions.
    if both_tables_exist(&transaction).await? {
        transaction
            .execute_unprepared(
                "CREATE TRIGGER IF NOT EXISTS worktracker_sprint_suggestion_cleanup_local_source
                    AFTER DELETE ON agent_runs FOR EACH ROW
                    BEGIN DELETE FROM worktracker_sprint_suggestion WHERE run_id = OLD.id; END;",
            )
            .await?;
    }
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS ticketry_sprint_suggestion_provenance_migration (
                 migration_id TEXT NOT NULL PRIMARY KEY
             );",
        )
        .await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR IGNORE INTO ticketry_sprint_suggestion_provenance_migration VALUES (?)",
            [MIGRATION_ID.into()],
        ))
        .await?;
    transaction.commit().await
}

async fn both_tables_exist(connection: &impl ConnectionTrait) -> Result<bool, DbErr> {
    let present = connection
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS present FROM sqlite_schema WHERE type = 'table'
             AND name IN ('agent_runs', 'worktracker_sprint_suggestion')",
        ))
        .await?
        .map(|row| row.try_get::<i64>("", "present"))
        .transpose()?
        .unwrap_or(0);
    Ok(present == 2)
}

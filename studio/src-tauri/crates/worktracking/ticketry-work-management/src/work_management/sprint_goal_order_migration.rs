//! Allow equal Sprint Goal positions and keep UUID as the lookup tie-breaker.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

pub const MIGRATION_ID: &str = "20261210-0077-sprint-goal-order";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    transaction
        .execute_unprepared(
            "DROP INDEX IF EXISTS worktracker_sprint_goal_position_idx;
             DROP INDEX IF EXISTS board_sync_sprint_goal_position_idx;
             CREATE INDEX IF NOT EXISTS worktracker_sprint_goal_order_idx
               ON worktracker_sprint_goal(sprint_id, position, id);
             CREATE TABLE IF NOT EXISTS ticketry_sprint_goal_order_migration (
               migration_id TEXT NOT NULL PRIMARY KEY
             );",
        )
        .await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR IGNORE INTO ticketry_sprint_goal_order_migration VALUES (?)",
            [MIGRATION_ID.into()],
        ))
        .await?;
    transaction.commit().await
}

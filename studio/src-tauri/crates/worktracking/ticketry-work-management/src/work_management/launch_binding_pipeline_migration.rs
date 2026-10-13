//! Add nullable, versioned pipeline JSON without rewriting existing bindings.
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

pub const VERSION: i32 = 1;
pub const MIGRATION_ID: &str = "0066_launch_binding_pipeline";
pub const LEDGER_TABLE: &str = "ticketry_launch_binding_pipeline_migration";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    let columns = transaction
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA table_info('worktracker_launchbinding')".to_owned(),
        ))
        .await?;
    let present = columns
        .iter()
        .any(|row| row.try_get::<String>("", "name").as_deref() == Ok("pipeline"));
    let applied = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",
            [LEDGER_TABLE.into()],
        ))
        .await?
        .is_some();
    if applied && !columns.is_empty() && !present {
        return Err(DbErr::Custom(
            "pipeline migration ledger exists but the column is absent".to_owned(),
        ));
    }
    if !applied {
        if !columns.is_empty() && !present {
            transaction.execute_unprepared("ALTER TABLE worktracker_launchbinding ADD COLUMN pipeline text NULL CHECK (pipeline IS NULL OR (json_valid(pipeline) AND json_type(pipeline) = 'object'))").await?;
        }
        transaction.execute_unprepared(&format!("CREATE TABLE {LEDGER_TABLE} (singleton INTEGER PRIMARY KEY CHECK (singleton = 1), version INTEGER NOT NULL CHECK (version = 1), migration_id TEXT NOT NULL); INSERT INTO {LEDGER_TABLE} VALUES (1, 1, '{MIGRATION_ID}')")).await?;
    }
    transaction.commit().await
}

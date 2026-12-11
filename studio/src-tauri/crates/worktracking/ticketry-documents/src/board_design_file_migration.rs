use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, TransactionTrait};

pub const MIGRATION_ID: &str = "20261210-0080-board-design-files";
pub const LOCAL_ROOT_MIGRATION_ID: &str = "20261210-0082-board-design-file-local-root";
pub const DECLINED_DIGEST_MIGRATION_ID: &str = "20261210-0090-board-design-file-declined-digest";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_design_file (
           id TEXT PRIMARY KEY NOT NULL,
           task_id TEXT NOT NULL,
           relative_path TEXT NOT NULL,
           content_digest TEXT,
           local_observed_digest TEXT,
           UNIQUE(task_id, relative_path)
         );
         CREATE INDEX IF NOT EXISTS board_design_file_digest_idx
           ON board_design_file(content_digest) WHERE content_digest IS NOT NULL;
         CREATE TABLE IF NOT EXISTS board_design_file_retention (
           entry_id TEXT PRIMARY KEY NOT NULL,
           content_digest TEXT NOT NULL,
           retain_until INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS ticketry_board_design_files_migration (
           migration_id TEXT PRIMARY KEY NOT NULL
         );",
        )
        .await?;
    transaction
        .execute_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Sqlite,
            "INSERT OR IGNORE INTO ticketry_board_design_files_migration VALUES (?)",
            [MIGRATION_ID.into()],
        ))
        .await?;
    transaction.commit().await
}

pub async fn install_local_root(database: &DatabaseConnection) -> Result<(), DbErr> {
    add_local_column(database, LOCAL_ROOT_MIGRATION_ID, "local_observed_root").await
}

/// The shared version a newly chosen folder kept its own differing copy
/// against. A later shared version replaces that copy; this one does not.
pub async fn install_declined_digest(database: &DatabaseConnection) -> Result<(), DbErr> {
    add_local_column(
        database,
        DECLINED_DIGEST_MIGRATION_ID,
        "local_declined_digest",
    )
    .await
}

async fn add_local_column(
    database: &DatabaseConnection,
    migration_id: &str,
    column: &str,
) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    let applied = transaction
        .query_one_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Sqlite,
            "SELECT migration_id FROM ticketry_board_design_files_migration WHERE migration_id = ?",
            [migration_id.into()],
        ))
        .await?;
    if applied.is_none() {
        transaction
            .execute_unprepared(&format!(
                "ALTER TABLE board_design_file ADD COLUMN {column} TEXT"
            ))
            .await?;
        transaction
            .execute_raw(sea_orm::Statement::from_sql_and_values(
                sea_orm::DbBackend::Sqlite,
                "INSERT INTO ticketry_board_design_files_migration VALUES (?)",
                [migration_id.into()],
            ))
            .await?;
    }
    transaction.commit().await
}

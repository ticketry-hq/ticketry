use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

pub const MIGRATION_ID: &str = "20261210-0076-board-attachment-digest";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    if transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM pragma_table_info('worktracker_attachment') WHERE name='content_digest'",
        ))
        .await?
        .is_none()
    {
        transaction
            .execute_unprepared(
                "ALTER TABLE worktracker_attachment ADD COLUMN content_digest TEXT NULL;
             CREATE INDEX worktracker_attachment_content_digest_idx
               ON worktracker_attachment(content_digest) WHERE content_digest IS NOT NULL;",
            )
            .await?;
    }
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS ticketry_attachment_digest_migration (
           migration_id TEXT NOT NULL PRIMARY KEY
         );",
        )
        .await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR IGNORE INTO ticketry_attachment_digest_migration VALUES (?)",
            [MIGRATION_ID.into()],
        ))
        .await?;
    transaction.commit().await
}

//! Reclaim a replaced file only after its retention period and after the
//! local writer has ruled out a current document or attachment reference.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr,
    SqliteTransactionMode, Statement, TransactionOptions, TransactionTrait,
};

use crate::{blob_store::valid_digest, BoardBlobStore};

/// How long a replaced design-file version stays readable, in seconds.
pub(crate) const RETENTION_SECONDS: i64 = 30 * 24 * 60 * 60;

/// Retain the current content before replacing a design-file digest. Call in
/// the same write reservation as the design-file update.
pub async fn retain_replaced_design_file(
    transaction: &DatabaseTransaction,
    file_id: &str,
    next_digest: Option<&str>,
) -> Result<(), DbErr> {
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "INSERT INTO board_design_file_retention(entry_id, content_digest, retain_until)
                 SELECT ?, file.content_digest, ({wall} / 1000) + {RETENTION_SECONDS}
                 FROM {table} file CROSS JOIN board_sync_clock
                 WHERE singleton = 1 AND file.id = ?
                   AND file.content_digest IS NOT NULL AND file.content_digest IS NOT ?",
                wall = crate::clock::WALL_MILLIS,
                table = crate::design_file_identity::TABLE,
            ),
            [
                uuid::Uuid::new_v4().simple().to_string().into(),
                file_id.into(),
                next_digest.map(str::to_owned).into(),
            ],
        ))
        .await?;
    Ok(())
}

/// Reclaim expired replacements while holding the same SQLite writer
/// reservation as content publication. Unpublished staging paths are outside
/// the digest namespace visited here.
pub async fn expire_board_design_files(
    database: &DatabaseConnection,
    files: &BoardBlobStore,
) -> Result<(), DbErr> {
    if database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'board_sync_clock'",
        ))
        .await?
        .is_none()
    {
        return Ok(());
    }
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    let expired = transaction.query_all_raw(Statement::from_string(
        DbBackend::Sqlite,
        format!("SELECT r.content_digest AS digest FROM board_design_file_retention r
         WHERE NOT EXISTS (SELECT 1 FROM board_design_file d
             WHERE d.content_digest=r.content_digest OR d.local_observed_digest=r.content_digest)
           AND NOT EXISTS (SELECT 1 FROM worktracker_attachment a WHERE a.content_digest=r.content_digest)
         GROUP BY r.content_digest HAVING MAX(r.retain_until) <= (
             SELECT {wall} / 1000 FROM board_sync_clock WHERE singleton = 1
         )", wall = crate::clock::WALL_MILLIS),
    )).await?;
    for row in expired {
        let digest: String = row.try_get("", "digest")?;
        if valid_digest(&digest) {
            files
                .expire(&digest)
                .map_err(|error| DbErr::Custom(error.to_string()))?;
        }
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "DELETE FROM board_design_file_retention WHERE content_digest = ?",
                [digest.into()],
            ))
            .await?;
    }
    transaction.commit().await
}

#[cfg(test)]
mod tests {
    use sea_orm::Database;

    use super::*;

    async fn database() -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "CREATE TABLE board_sync_clock(singleton INTEGER PRIMARY KEY, wall_override_ms INTEGER);
                 INSERT INTO board_sync_clock VALUES (1, 1000);
                 CREATE TABLE board_design_file(id TEXT PRIMARY KEY, content_digest TEXT, local_observed_digest TEXT);
                 CREATE TABLE worktracker_attachment(content_digest TEXT);
                 CREATE TABLE board_design_file_retention(entry_id TEXT PRIMARY KEY, content_digest TEXT, retain_until INTEGER);",
            )
            .await
            .unwrap();
        database
    }

    async fn retention_count(database: &DatabaseConnection) -> i64 {
        database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT COUNT(*) n FROM board_design_file_retention",
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get("", "n")
            .unwrap()
    }

    #[tokio::test]
    async fn an_unshared_database_needs_no_board_clock() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        let directory = tempfile::tempdir().unwrap();
        let blobs = BoardBlobStore::new(directory.path());
        expire_board_design_files(&database, &blobs).await.unwrap();
    }

    #[tokio::test]
    async fn an_ordinary_replacement_expires_at_thirty_days_without_a_peer() {
        let database = database().await;
        let directory = tempfile::tempdir().unwrap();
        let blobs = BoardBlobStore::new(directory.path());
        let replaced = blobs.store(b"former document").unwrap();
        let current = blobs.store(b"current document").unwrap();
        let transaction = database.begin().await.unwrap();
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO board_design_file VALUES ('document', ?, NULL)",
                [replaced.as_str().into()],
            ))
            .await
            .unwrap();
        retain_replaced_design_file(&transaction, "document", Some(&replaced))
            .await
            .unwrap();
        retain_replaced_design_file(&transaction, "document", Some(&current))
            .await
            .unwrap();
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE board_design_file SET content_digest = ? WHERE id = 'document'",
                [current.as_str().into()],
            ))
            .await
            .unwrap();
        transaction.commit().await.unwrap();

        assert_eq!(retention_count(&database).await, 1);
        crate::set_wall_clock_override(&database, Some(2_592_000_999))
            .await
            .unwrap();
        expire_board_design_files(&database, &blobs).await.unwrap();
        assert_eq!(blobs.read(&replaced).unwrap(), b"former document");

        crate::set_wall_clock_override(&database, Some(2_592_001_000))
            .await
            .unwrap();
        expire_board_design_files(&database, &blobs).await.unwrap();
        assert_eq!(
            blobs.read(&replaced).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(blobs.read(&current).unwrap(), b"current document");
        assert_eq!(retention_count(&database).await, 0);
    }

    #[tokio::test]
    async fn referenced_and_recently_retained_digests_are_kept() {
        let database = database().await;
        let directory = tempfile::tempdir().unwrap();
        let blobs = BoardBlobStore::new(directory.path());
        let current = blobs.store(b"current").unwrap();
        let observed = blobs.store(b"local observation").unwrap();
        let attachment = blobs.store(b"attachment").unwrap();
        let recent = blobs.store(b"recently replaced twice").unwrap();
        let staging = directory.path().join("media/board-blobs/.receive-fixture");
        std::fs::write(&staging, b"in flight").unwrap();

        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO board_design_file VALUES ('document', ?, ?)",
                [current.as_str().into(), observed.as_str().into()],
            ))
            .await
            .unwrap();
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO worktracker_attachment VALUES (?)",
                [attachment.as_str().into()],
            ))
            .await
            .unwrap();
        for (index, (digest, retain_until)) in [
            (&current, 1),
            (&observed, 1),
            (&attachment, 1),
            (&recent, 1),
            (&recent, 2),
        ]
        .into_iter()
        .enumerate()
        {
            database
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "INSERT INTO board_design_file_retention VALUES (?, ?, ?)",
                    [
                        index.to_string().into(),
                        digest.as_str().into(),
                        retain_until.into(),
                    ],
                ))
                .await
                .unwrap();
        }
        expire_board_design_files(&database, &blobs).await.unwrap();
        for digest in [&current, &observed, &attachment, &recent] {
            assert!(blobs.read(digest).is_ok());
        }
        assert_eq!(std::fs::read(staging).unwrap(), b"in flight");
        assert_eq!(retention_count(&database).await, 5);
    }
}

//! The receiving Mac's whole database is backed up before a join replaces its
//! board. A committed join keeps the file as the user's recovery copy; a file
//! from an attempt whose replacement never committed is discarded.

use std::{
    fs::OpenOptions,
    path::{Path, PathBuf},
};

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};

use super::number_reserves::{join_backup_recorded, BoardNumberGrant};

/// Write a private copy of the committed database and make it durable. The
/// caller's reserved writer may have staged changes; `VACUUM INTO` runs on
/// another pooled connection and sees only the committed database.
pub(crate) async fn back_up(
    database: &DatabaseConnection,
    directory: &Path,
    filename: &str,
) -> Result<PathBuf, DbErr> {
    let path = directory.join(filename);
    let name = path
        .to_str()
        .ok_or_else(|| DbErr::Custom("Board backup path is not UTF-8.".into()))?
        .to_owned();
    blocking({
        let path = path.clone();
        move || create_private(&path)
    })
    .await?;
    if let Err(error) = database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "VACUUM INTO ?",
            [name.into()],
        ))
        .await
    {
        discard(path).await;
        return Err(error);
    }
    // The backup must reach disk before any replace can commit.
    let synced = blocking({
        let path = path.clone();
        let directory = directory.to_owned();
        move || {
            std::fs::File::open(&path)?.sync_all()?;
            std::fs::File::open(&directory)?.sync_all()
        }
    })
    .await;
    if let Err(error) = synced {
        discard(path).await;
        return Err(error);
    }
    Ok(path)
}

/// After a failed commit, remove the backup only once the committed database
/// confirms that no replacement recorded it. An unconfirmed outcome keeps it.
pub(crate) async fn discard_uncommitted(
    database: &DatabaseConnection,
    grant: &BoardNumberGrant,
    backup: PathBuf,
) {
    let Some(filename) = backup.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    if let Ok(false) = join_backup_recorded(database, grant, filename).await {
        discard(backup).await;
    }
}

fn create_private(path: &Path) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map(drop)
}

async fn discard(path: PathBuf) {
    let _ = blocking(move || std::fs::remove_file(path)).await;
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Result<T, DbErr> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| DbErr::Custom(error.to_string()))?
        .map_err(|error| DbErr::Custom(error.to_string()))
}

#[cfg(test)]
mod tests {
    use sea_orm::Database;

    use super::*;

    fn grant() -> BoardNumberGrant {
        serde_json::from_value(serde_json::json!({
            "id": "grant", "donor": "source", "recipient": "receiver", "purpose": "Join",
            "ranges": [], "overflow": {"first": "1", "step": "1"}, "remainder": null,
        }))
        .unwrap()
    }

    async fn store(directory: &Path) -> DatabaseConnection {
        let path = directory.join("board.sqlite");
        let db = Database::connect(format!("sqlite://{}?mode=rwc", path.display()))
            .await
            .unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_number_grants (grant_id TEXT PRIMARY KEY, join_backup TEXT);
             INSERT INTO board_number_grants VALUES ('grant', NULL);",
        )
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn a_failed_commit_discards_a_backup_no_join_recorded() {
        let directory = tempfile::tempdir().unwrap();
        let db = store(directory.path()).await;
        let backup = back_up(&db, directory.path(), "board-before-join-1.sqlite")
            .await
            .unwrap();
        assert!(backup.exists());
        discard_uncommitted(&db, &grant(), backup.clone()).await;
        assert!(!backup.exists());
    }

    #[tokio::test]
    async fn a_backup_recorded_by_a_committed_join_is_kept() {
        let directory = tempfile::tempdir().unwrap();
        let db = store(directory.path()).await;
        let backup = back_up(&db, directory.path(), "board-before-join-2.sqlite")
            .await
            .unwrap();
        db.execute_unprepared(
            "UPDATE board_number_grants SET join_backup = 'board-before-join-2.sqlite'",
        )
        .await
        .unwrap();
        discard_uncommitted(&db, &grant(), backup.clone()).await;
        assert!(backup.exists());
    }
}

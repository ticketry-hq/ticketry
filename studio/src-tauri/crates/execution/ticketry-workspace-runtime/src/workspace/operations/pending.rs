//! Whether a workspace operation is still in flight. A board join refuses to
//! replace the board until every journaled operation has settled.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

/// A journal that is not installed holds no pending operation.
pub async fn has_pending_workspace_operations(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    let installed = db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'workspace_operations'",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(false);
    }
    Ok(db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM workspace_operations
             WHERE state IN ('prepared', 'leased', 'cleanup_pending') LIMIT 1",
        ))
        .await?
        .is_some())
}

#[cfg(test)]
mod tests {
    use sea_orm::Database;

    use super::*;

    #[tokio::test]
    async fn a_missing_journal_holds_no_pending_operation_and_a_leased_one_does() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        assert!(!has_pending_workspace_operations(&db).await.unwrap());

        db.execute_unprepared(
            "CREATE TABLE workspace_operations (state TEXT);
             INSERT INTO workspace_operations VALUES ('settled');",
        )
        .await
        .unwrap();
        assert!(!has_pending_workspace_operations(&db).await.unwrap());

        db.execute_unprepared("INSERT INTO workspace_operations VALUES ('leased')")
            .await
            .unwrap();
        assert!(has_pending_workspace_operations(&db).await.unwrap());
    }
}

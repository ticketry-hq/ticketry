//! Whether this Mac still owes terminal cleanup. A board join refuses to
//! replace the board until every owed cleanup has settled.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

const PENDING: [(&str, &str); 2] = [
    (
        "agent_terminal_sessions",
        "SELECT 1 FROM agent_terminal_sessions WHERE runtime_cleanup_pending LIMIT 1",
    ),
    (
        "terminal_cleanup_effects",
        "SELECT 1 FROM terminal_cleanup_effects
         WHERE state IN ('prepared', 'leased', 'cleanup_pending') LIMIT 1",
    ),
];

/// A table that is not installed holds no pending cleanup.
pub async fn has_pending_terminal_cleanup(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    for (table, pending) in PENDING {
        if installed(db, table).await? && found(db, pending, []).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn installed(db: &impl ConnectionTrait, table: &str) -> Result<bool, DbErr> {
    found(
        db,
        "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?",
        [table.into()],
    )
    .await
}

async fn found<const N: usize>(
    db: &impl ConnectionTrait,
    sql: &str,
    values: [sea_orm::Value; N],
) -> Result<bool, DbErr> {
    Ok(db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            sql,
            values,
        ))
        .await?
        .is_some())
}

#[cfg(test)]
mod tests {
    use sea_orm::Database;

    use super::*;

    #[tokio::test]
    async fn missing_tables_hold_no_pending_cleanup_and_owed_rows_do() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        assert!(!has_pending_terminal_cleanup(&db).await.unwrap());

        db.execute_unprepared(
            "CREATE TABLE terminal_cleanup_effects (state TEXT);
             INSERT INTO terminal_cleanup_effects VALUES ('settled');",
        )
        .await
        .unwrap();
        assert!(!has_pending_terminal_cleanup(&db).await.unwrap());

        db.execute_unprepared("INSERT INTO terminal_cleanup_effects VALUES ('leased')")
            .await
            .unwrap();
        assert!(has_pending_terminal_cleanup(&db).await.unwrap());
    }
}

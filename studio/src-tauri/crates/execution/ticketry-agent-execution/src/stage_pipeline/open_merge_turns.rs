//! Whether any module still has a merge turn. A board join refuses to replace
//! the board while a merge holds or waits for a module.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

/// A merge-turn table that is not installed holds no turn.
pub async fn has_open_merge_turns(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    let installed = db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'merge_turns'",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(false);
    }
    Ok(db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM merge_turns LIMIT 1",
        ))
        .await?
        .is_some())
}

#[cfg(test)]
mod tests {
    use sea_orm::Database;

    use super::*;

    #[tokio::test]
    async fn a_missing_table_holds_no_turn_and_a_queued_turn_is_open() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        assert!(!has_open_merge_turns(&db).await.unwrap());

        db.execute_unprepared("CREATE TABLE merge_turns (id TEXT)")
            .await
            .unwrap();
        assert!(!has_open_merge_turns(&db).await.unwrap());

        db.execute_unprepared("INSERT INTO merge_turns VALUES ('turn')")
            .await
            .unwrap();
        assert!(has_open_merge_turns(&db).await.unwrap());
    }
}

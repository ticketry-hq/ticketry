use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};

// This exact expression is used by capture triggers as well as reads. A fixed
// test clock therefore reaches every pooled writer, not just its constructor.
pub(crate) const WALL_MILLIS: &str =
    "COALESCE(wall_override_ms, CAST(unixepoch('subsec') * 1000 AS INTEGER))";

pub async fn set_wall_clock_override(
    database: &DatabaseConnection,
    millis: Option<i64>,
) -> Result<(), DbErr> {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE board_sync_clock SET wall_override_ms = ? WHERE singleton = 1",
            [millis.into()],
        ))
        .await?;
    Ok(())
}

pub async fn read_wall_clock(database: &DatabaseConnection) -> Result<i64, DbErr> {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("SELECT {WALL_MILLIS} AS wall_ms FROM board_sync_clock WHERE singleton = 1"),
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("board clock is not installed".into()))?
        .try_get("", "wall_ms")
}

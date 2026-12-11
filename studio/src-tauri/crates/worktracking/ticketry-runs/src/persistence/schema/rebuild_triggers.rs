//! Carry a table's triggers across a SQLite copy-and-rename rebuild.
//!
//! `DROP TABLE` discards every trigger attached to the table, including ones
//! other capabilities installed earlier in startup (the sprint-suggestion
//! cleanup and board run-presence capture both fire on `agent_runs`).

use sea_orm::{ConnectionTrait, DbBackend, Statement};

use super::{storage, RunsPersistenceError};

/// The definitions of the triggers attached to `table`, in creation order.
pub(super) async fn read(
    database: &impl ConnectionTrait,
    table: &str,
) -> Result<Vec<String>, RunsPersistenceError> {
    database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT sql FROM sqlite_schema
             WHERE type = 'trigger' AND tbl_name = ? AND sql IS NOT NULL
             ORDER BY rowid",
            [table.into()],
        ))
        .await
        .map_err(storage)?
        .into_iter()
        .map(|row| row.try_get::<String>("", "sql").map_err(storage))
        .collect()
}

/// Recreate the triggers `read` returned once the rebuilt table has its name.
pub(super) async fn replay(
    database: &impl ConnectionTrait,
    definitions: &[String],
) -> Result<(), RunsPersistenceError> {
    for definition in definitions {
        database
            .execute_unprepared(definition)
            .await
            .map_err(storage)?;
    }
    Ok(())
}

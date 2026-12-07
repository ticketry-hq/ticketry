//! A run's first authenticated MCP handshake, written once.
//!
//! The MCP listener calls [`record_first_mcp_handshake`] after a run-mode
//! envelope authenticates. Only the first call writes: later handshakes (a
//! reconnect, a second bridge for the same run) keep the first time and
//! folder. Nothing here authenticates or wakes status listeners; the chat
//! host reads the two columns after a ticket chat's first turn ends.

use sea_orm::{ConnectionTrait, DbBackend, Statement};

use super::{timestamp, RunsPersistenceError};

/// Records `agent_run_id`'s first handshake and the bridge's folder. `true`
/// only for the call that set it; an unknown run or a run that already has a
/// handshake writes nothing and answers `false`.
pub async fn record_first_mcp_handshake(
    database: &impl ConnectionTrait,
    agent_run_id: &str,
    cwd: Option<&str>,
) -> Result<bool, RunsPersistenceError> {
    let written = database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET mcp_handshake_at = ?, mcp_handshake_cwd = ?
             WHERE id = ? AND mcp_handshake_at IS NULL",
            [
                timestamp::database_now().into(),
                cwd.map(str::to_owned).into(),
                agent_run_id.into(),
            ],
        ))
        .await?;
    Ok(written.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};

    use super::*;
    use crate::persistence::schema::reconcile_agent_run_columns;

    async fn store() -> sea_orm::DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "CREATE TABLE agent_runs (id TEXT PRIMARY KEY, status TEXT);
                 INSERT INTO agent_runs VALUES ('run-1', 'running');",
            )
            .await
            .unwrap();
        reconcile_agent_run_columns(&database).await.unwrap();
        database
    }

    async fn handshake(database: &sea_orm::DatabaseConnection) -> (Option<String>, Option<String>) {
        let row = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT mcp_handshake_at, mcp_handshake_cwd FROM agent_runs WHERE id = 'run-1'",
            ))
            .await
            .unwrap()
            .unwrap();
        (
            row.try_get("", "mcp_handshake_at").unwrap(),
            row.try_get("", "mcp_handshake_cwd").unwrap(),
        )
    }

    #[tokio::test]
    async fn an_upgraded_store_gains_both_columns_empty() {
        let database = store().await;
        assert_eq!(handshake(&database).await, (None, None));
    }

    #[tokio::test]
    async fn mcp_handshake_is_written_once_and_keeps_the_first_folder() {
        let database = store().await;
        assert!(
            record_first_mcp_handshake(&database, "run-1", Some("/work/a"))
                .await
                .unwrap()
        );
        let (first_at, first_cwd) = handshake(&database).await;
        assert!(first_at.is_some());
        assert_eq!(first_cwd.as_deref(), Some("/work/a"));

        assert!(
            !record_first_mcp_handshake(&database, "run-1", Some("/work/b"))
                .await
                .unwrap()
        );
        assert_eq!(handshake(&database).await, (first_at, first_cwd));
    }

    #[tokio::test]
    async fn mcp_handshake_without_a_folder_or_for_an_unknown_run() {
        let database = store().await;
        assert!(!record_first_mcp_handshake(&database, "run-9", Some("/x"))
            .await
            .unwrap());
        assert!(record_first_mcp_handshake(&database, "run-1", None)
            .await
            .unwrap());
        let (at, cwd) = handshake(&database).await;
        assert!(at.is_some());
        assert_eq!(cwd, None);
    }
}

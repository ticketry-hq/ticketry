//! Records a delegated chat child's launch as already applied.
//!
//! T3 itself started the child thread when the parent's
//! `delegated_task.request` was accepted, so no executor may claim, send or
//! retry this launch. The chat host prepares the child's Agent Run and
//! Launch Effect only after it verified the child thread, and in that same
//! transaction marks the effect applied with the thread as its evidence:
//! launch recovery never sees it prepared, and the chat watcher, which
//! follows applied chat runs, picks it up.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};
use serde_json::json;

use super::{timestamp, RunsPersistenceError, RunsPersistenceErrorCode};

/// Marks the prepared chat effect `effect_id` applied, in the caller's
/// preparation transaction, with the delegated child thread as evidence.
pub async fn apply_delegated_effect_in(
    transaction: &DatabaseTransaction,
    effect_id: &str,
    environment_id: &str,
    child_thread_id: &str,
) -> Result<(), RunsPersistenceError> {
    let now = timestamp::database_now();
    let evidence = json!({
        "delegated": true,
        "t3EnvironmentId": environment_id,
        "t3ThreadId": child_thread_id,
    })
    .to_string();
    let changed = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE runs_launch_effects
             SET state = 'applied', applied_at = ?, updated_at = ?, runtime_evidence = ?
             WHERE effect_id = ? AND state = 'prepared' AND host = 't3_thread'",
            [
                now.clone().into(),
                now.into(),
                evidence.into(),
                effect_id.into(),
            ],
        ))
        .await?
        .rows_affected();
    if changed != 1 {
        return Err(RunsPersistenceError::new(
            RunsPersistenceErrorCode::LaunchConflict,
            "The delegated launch is not a prepared chat launch.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sea_orm::{Database, DatabaseConnection, TransactionTrait};

    use super::*;

    async fn store() -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "CREATE TABLE runs_launch_effects (
                     effect_id TEXT PRIMARY KEY, host TEXT NOT NULL, state TEXT NOT NULL,
                     applied_at TEXT, updated_at TEXT, runtime_evidence TEXT);
                 INSERT INTO runs_launch_effects (effect_id, host, state)
                 VALUES ('chat', 't3_thread', 'prepared'), ('tmux', 'tmux', 'prepared');",
            )
            .await
            .unwrap();
        database
    }

    async fn apply(database: &DatabaseConnection, effect: &str) -> Result<(), RunsPersistenceError> {
        let transaction = database.begin().await.unwrap();
        let result = apply_delegated_effect_in(&transaction, effect, "env-1", "thread:child").await;
        transaction.commit().await.unwrap();
        result
    }

    #[tokio::test]
    async fn a_prepared_chat_effect_is_applied_once_with_its_thread() {
        let database = store().await;
        apply(&database, "chat").await.unwrap();
        let row = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT state, applied_at, runtime_evidence FROM runs_launch_effects
                 WHERE effect_id = 'chat'"
                    .to_owned(),
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.try_get::<String>("", "state").unwrap(), "applied");
        assert!(row.try_get::<Option<String>>("", "applied_at").unwrap().is_some());
        let evidence: serde_json::Value =
            serde_json::from_str(&row.try_get::<String>("", "runtime_evidence").unwrap()).unwrap();
        assert_eq!(evidence["t3ThreadId"], "thread:child");
        assert_eq!(evidence["t3EnvironmentId"], "env-1");
        let again = apply(&database, "chat").await.unwrap_err();
        assert_eq!(again.code(), RunsPersistenceErrorCode::LaunchConflict);
    }

    #[tokio::test]
    async fn only_a_chat_effect_is_applied() {
        let database = store().await;
        let error = apply(&database, "tmux").await.unwrap_err();
        assert_eq!(error.code(), RunsPersistenceErrorCode::LaunchConflict);
        let missing = apply(&database, "none").await.unwrap_err();
        assert_eq!(missing.code(), RunsPersistenceErrorCode::LaunchConflict);
    }
}

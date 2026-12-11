//! Two preparation participants in one launch transaction.
//!
//! A Graph Run child launched on the chat host needs its campaign claim and
//! the chat host's journal rows to commit with the launch, or not at all.
//! The pair calls the first participant, then the second, inside the same
//! transaction; an error from either aborts it, so neither leaves a write.

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;

use crate::board_chat_move::FreshBoardChatMove;

use super::intent::LaunchIntent;
use super::launch_preparation::LaunchPreparationParticipant;
use super::RunsPersistenceError;

/// Runs `.0` then `.1` in the caller's preparation transaction.
pub struct ParticipantPair<'a>(
    pub &'a dyn LaunchPreparationParticipant,
    pub &'a dyn LaunchPreparationParticipant,
);

#[async_trait]
impl LaunchPreparationParticipant for ParticipantPair<'_> {
    fn fresh_board_chat_move(&self) -> Option<&FreshBoardChatMove<'_>> {
        self.0
            .fresh_board_chat_move()
            .or_else(|| self.1.fresh_board_chat_move())
    }

    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        self.0.prepare_in(transaction, intent, reused).await?;
        self.1.prepare_in(transaction, intent, reused).await
    }
}

#[cfg(test)]
mod tests {
    use sea_orm::{
        ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement, TransactionTrait,
    };

    use super::*;
    use crate::{RunHostKind, RunsPersistenceErrorCode};

    struct Writes(&'static str);

    #[async_trait]
    impl LaunchPreparationParticipant for Writes {
        async fn prepare_in(
            &self,
            transaction: &DatabaseTransaction,
            _intent: &LaunchIntent,
            _reused: bool,
        ) -> Result<(), RunsPersistenceError> {
            transaction
                .execute_unprepared(&format!("INSERT INTO marks VALUES ('{}')", self.0))
                .await
                .map(drop)
                .map_err(|error| {
                    RunsPersistenceError::new(RunsPersistenceErrorCode::Storage, error.to_string())
                })
        }
    }

    struct Refuses;

    #[async_trait]
    impl LaunchPreparationParticipant for Refuses {
        async fn prepare_in(
            &self,
            _transaction: &DatabaseTransaction,
            _intent: &LaunchIntent,
            _reused: bool,
        ) -> Result<(), RunsPersistenceError> {
            Err(RunsPersistenceError::new(
                RunsPersistenceErrorCode::Storage,
                "second participant refused",
            ))
        }
    }

    fn intent() -> LaunchIntent {
        LaunchIntent {
            chat_environment_id: None,
            effect_id: "effect".into(),
            agent_run_id: "run".into(),
            automation_attempt_id: None,
            request_id: "request".into(),
            project_id: "project".into(),
            issue_id: "issue".into(),
            scope: "task".into(),
            provider: Some("claude".into()),
            target_kind: "task".into(),
            target_id: "issue".into(),
            policy_reference: None,
            host: RunHostKind::T3Thread,
        }
    }

    async fn database() -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared("CREATE TABLE marks (name TEXT NOT NULL)")
            .await
            .unwrap();
        database
    }

    async fn marks(database: &DatabaseConnection) -> Vec<String> {
        database
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT name FROM marks ORDER BY rowid".to_owned(),
            ))
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("", "name").unwrap())
            .collect()
    }

    #[tokio::test]
    async fn participant_pair_runs_both_in_order_in_one_transaction() {
        let database = database().await;
        let transaction = database.begin().await.unwrap();
        ParticipantPair(&Writes("claim"), &Writes("journal"))
            .prepare_in(&transaction, &intent(), false)
            .await
            .unwrap();
        transaction.commit().await.unwrap();
        assert_eq!(marks(&database).await, ["claim", "journal"]);
    }

    #[tokio::test]
    async fn participant_pair_failing_second_rolls_back_the_first() {
        let database = database().await;
        let transaction = database.begin().await.unwrap();
        let error = ParticipantPair(&Writes("claim"), &Refuses)
            .prepare_in(&transaction, &intent(), false)
            .await
            .unwrap_err();
        assert_eq!(error.code(), RunsPersistenceErrorCode::Storage);
        // The preparation aborts on the error, as prepare_launch_with does.
        transaction.rollback().await.unwrap();
        assert!(marks(&database).await.is_empty());
    }
}

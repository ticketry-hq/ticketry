//! Reserve Move provenance in the ordinary launch transaction and settle it
//! after the destination's first message is confirmed.

use std::path::Path;

use async_trait::async_trait;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection,
    DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter, SqliteTransactionMode,
    TransactionOptions, TransactionTrait,
};
use ticketry_entities::{agent_run, launch_effect, BoardChatMoveReceiptEntity};

use crate::{
    work_item_id_forms, LaunchIntent, LaunchPreparationParticipant, RunHostKind,
    RunsPersistenceError,
};

use super::{
    as_movement, conflict,
    fresh_authority::{authority_refusal, source_live},
    receipt_model, validate, BoardChatMove,
};

/// The Move identity (with an empty destination thread), fenced to the
/// verified checkout as part of normal ticket launch preparation.
pub struct FreshBoardChatMove<'a> {
    pub movement: &'a BoardChatMove,
    pub checkout: &'a Path,
    pub requester_person_id: &'a str,
    pub requires_remote_launch_consent: bool,
}

impl FreshBoardChatMove<'_> {
    /// Check the source-owned identity before resolving its external T3 URL.
    pub async fn verify_source(
        &self,
        database: &impl ConnectionTrait,
    ) -> Result<(), RunsPersistenceError> {
        validate_request(self.movement)?;
        if source_live(database, self.movement).await? == Some(true) {
            Ok(())
        } else {
            Err(conflict())
        }
    }

    pub(crate) async fn reserve_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        cwd: Option<&str>,
    ) -> Result<bool, RunsPersistenceError> {
        self.validate_intent(intent)?;
        if !self.checkout.is_absolute() || cwd.is_none() || cwd != self.checkout.to_str() {
            return Err(conflict());
        }

        let mut receipt = receipt_model(self.movement, "prepared");
        receipt.launch_request_id = Set(Some(intent.request_id.clone()));
        receipt.requester_person_id = Set(Some(self.requester_person_id.to_owned()));
        receipt.requires_remote_launch_consent = Set(Some(self.requires_remote_launch_consent));
        let receipt = receipt.insert(transaction).await?;
        if authority_refusal(transaction, &receipt).await?.is_some() {
            return Err(conflict());
        }
        self.verify_source(transaction).await?;
        Ok(self.movement.workflow_chat)
    }

    fn validate_intent(&self, intent: &LaunchIntent) -> Result<(), RunsPersistenceError> {
        let movement = self.movement;
        if intent.agent_run_id != movement.destination.run_id
            || intent.chat_environment_id.as_deref()
                != Some(movement.destination.environment_id.as_str())
            || intent.host != RunHostKind::T3Thread
            || intent.scope != "task"
            || intent.target_kind != "task"
            || !work_item_id_forms(&movement.issue_id).contains(&intent.issue_id)
            || !movement.destination.thread_id.is_empty()
        {
            return Err(conflict());
        }
        Ok(())
    }
}

#[async_trait]
impl LaunchPreparationParticipant for FreshBoardChatMove<'_> {
    fn fresh_board_chat_move(&self) -> Option<&FreshBoardChatMove<'_>> {
        Some(self)
    }

    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        _reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        self.validate_intent(intent)?;
        let receipt = move_row(transaction, self.movement)
            .await?
            .ok_or_else(conflict)?;
        if receipt.launch_request_id.as_deref() != Some(intent.request_id.as_str()) {
            return Err(conflict());
        }
        Ok(())
    }
}

/// Durable destination state for an authenticated Move operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FreshBoardChatMoveState {
    Unreserved,
    Pending,
    Failed,
    FailedBeforeLaunch(String),
    Settled(BoardChatMove),
}

/// Resolve the Move from its ordinary launch effect. A reserved receipt
/// prevents retries from resolving or starting another launch.
pub async fn settle_fresh_board_chat_move(
    database: &DatabaseConnection,
    movement: &BoardChatMove,
) -> Result<FreshBoardChatMoveState, RunsPersistenceError> {
    let tx = begin(database).await?;
    let state = match move_row(&tx, movement).await? {
        Some(row) => settle_in(&tx, movement, row).await?,
        None => FreshBoardChatMoveState::Unreserved,
    };
    tx.commit().await?;
    Ok(state)
}

/// Record a bounded user-facing refusal if no launch transaction won the
/// operation. The same writer lock fences this outcome against preparation.
pub async fn refuse_fresh_board_chat_move_before_launch(
    database: &DatabaseConnection,
    movement: &BoardChatMove,
    reason: &str,
) -> Result<FreshBoardChatMoveState, RunsPersistenceError> {
    let tx = begin(database).await?;
    let state = if let Some(row) = move_row(&tx, movement).await? {
        settle_in(&tx, movement, row).await?
    } else {
        validate_request(movement)?;
        if reason.trim().is_empty() || reason.len() > 512 || reason.chars().any(char::is_control) {
            return Err(conflict());
        }
        let mut receipt = receipt_model(movement, "failed");
        receipt.failure_before_launch = Set(Some(reason.to_owned()));
        receipt.insert(&tx).await?;
        FreshBoardChatMoveState::FailedBeforeLaunch(reason.to_owned())
    };
    tx.commit().await?;
    Ok(state)
}

async fn begin(database: &DatabaseConnection) -> Result<DatabaseTransaction, RunsPersistenceError> {
    Ok(database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?)
}

async fn settle_in(
    tx: &DatabaseTransaction,
    movement: &BoardChatMove,
    row: <BoardChatMoveReceiptEntity as EntityTrait>::Model,
) -> Result<FreshBoardChatMoveState, RunsPersistenceError> {
    if row.phase == "settled" {
        return Ok(FreshBoardChatMoveState::Settled(as_movement(
            movement.operation_id,
            row,
        )));
    }
    if row.phase == "failed" {
        return Ok(match row.failure_before_launch {
            Some(reason) => FreshBoardChatMoveState::FailedBeforeLaunch(reason),
            None => FreshBoardChatMoveState::Failed,
        });
    }
    let run_id = &movement.destination.run_id;
    let effect = launch_effect::Entity::find()
        .filter(launch_effect::Column::AgentRunId.eq(run_id))
        .one(tx)
        .await?
        .ok_or_else(conflict)?;
    if effect.state == "failed" {
        let mut row = row.into_active_model();
        row.phase = Set("failed".into());
        row.update(tx).await?;
        return Ok(FreshBoardChatMoveState::Failed);
    }
    if effect.state != "applied" {
        return Ok(FreshBoardChatMoveState::Pending);
    }

    let run = agent_run::Entity::find_by_id(run_id)
        .one(tx)
        .await?
        .ok_or_else(conflict)?;
    let thread = run.t3_thread_id.ok_or_else(conflict)?;
    if run.host != RunHostKind::T3_THREAD
        || run.scope != "task"
        || run.t3_environment_id.as_deref() != Some(movement.destination.environment_id.as_str())
        || !work_item_id_forms(&movement.issue_id).contains(&run.issue_id)
        || run.workflow_chat != movement.workflow_chat
        || thread == movement.source.thread_id
    {
        return Err(conflict());
    }
    let mut settled = movement.clone();
    settled.destination.thread_id = thread.clone();
    validate(&settled)?;
    let mut row = row.into_active_model();
    row.phase = Set("settled".into());
    row.destination_thread_id = Set(thread);
    row.update(tx).await?;
    Ok(FreshBoardChatMoveState::Settled(settled))
}

async fn move_row(
    database: &impl ConnectionTrait,
    expected: &BoardChatMove,
) -> Result<Option<<BoardChatMoveReceiptEntity as EntityTrait>::Model>, RunsPersistenceError> {
    let row = BoardChatMoveReceiptEntity::find_by_id(expected.operation_id.to_string())
        .one(database)
        .await?;
    if let Some(row) = &row {
        let mut identity = as_movement(expected.operation_id, row.clone());
        identity.destination.thread_id.clear();
        if identity != *expected {
            return Err(conflict());
        }
    }
    Ok(row)
}

fn validate_request(movement: &BoardChatMove) -> Result<(), RunsPersistenceError> {
    if !movement.destination.thread_id.is_empty() {
        return Err(conflict());
    }
    let mut checked = movement.clone();
    checked.destination.thread_id = movement.source.thread_id.clone();
    validate(&checked)
}

#[cfg(test)]
mod tests {
    use super::super::insert;
    use super::*;
    use crate::BoardChatMoveEndpoint;
    use sea_orm::DbBackend;

    fn request() -> BoardChatMove {
        BoardChatMove {
            operation_id: uuid::Uuid::new_v4(),
            issue_id: "ticket".into(),
            source: BoardChatMoveEndpoint {
                mac_id: "source".into(),
                run_id: "old-run".into(),
                environment_id: "source-environment".into(),
                thread_id: "original-thread".into(),
            },
            destination: BoardChatMoveEndpoint {
                mac_id: "destination".into(),
                run_id: "fresh-run".into(),
                environment_id: "destination-environment".into(),
                thread_id: String::new(),
            },
            workflow_chat: true,
        }
    }

    #[tokio::test]
    async fn retries_use_the_settled_receipt_and_reject_changed_source_identity() {
        let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        super::super::install(&database).await.unwrap();
        let mut request = request();
        assert_eq!(
            settle_fresh_board_chat_move(&database, &request)
                .await
                .unwrap(),
            FreshBoardChatMoveState::Unreserved
        );
        let mut receipt = request.clone();
        receipt.destination.thread_id = "fresh-thread".into();
        let tx = database.begin().await.unwrap();
        insert(&tx, &receipt, "settled").await.unwrap();
        tx.commit().await.unwrap();

        for _ in 0..2 {
            assert_eq!(
                settle_fresh_board_chat_move(&database, &request)
                    .await
                    .unwrap(),
                FreshBoardChatMoveState::Settled(receipt.clone())
            );
        }
        request.source.thread_id = "different-thread".into();
        assert!(settle_fresh_board_chat_move(&database, &request)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn pre_start_refusal_is_durable_without_reserving_another_operation() {
        let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        super::super::install(&database).await.unwrap();
        let request = request();
        let reason = "The destination needs a local provider sign-in.";
        let failure = FreshBoardChatMoveState::FailedBeforeLaunch(reason.to_owned());
        assert_eq!(
            refuse_fresh_board_chat_move_before_launch(&database, &request, reason)
                .await
                .unwrap(),
            failure
        );
        assert_eq!(
            refuse_fresh_board_chat_move_before_launch(&database, &request, "a different error")
                .await
                .unwrap(),
            failure
        );
        assert_eq!(
            settle_fresh_board_chat_move(&database, &request)
                .await
                .unwrap(),
            failure
        );
        let mut next = request.clone();
        next.operation_id = uuid::Uuid::new_v4();
        next.destination.run_id = "explicit-new-run".into();
        let tx = database.begin().await.unwrap();
        insert(&tx, &next, "prepared").await.unwrap();
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn definitive_launch_failure_stays_reserved_and_cleanup_pending_stays_uncertain() {
        let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        super::super::install(&database).await.unwrap();
        let table =
            sea_orm::Schema::new(DbBackend::Sqlite).create_table_from_entity(launch_effect::Entity);
        database
            .execute_raw(DbBackend::Sqlite.build(&table))
            .await
            .unwrap();
        database
            .execute_unprepared(
                "INSERT INTO runs_launch_effects (
                    effect_id, intent_version, agent_run_id, request_id, project_id,
                    issue_id, scope, target_kind, target_id, host, state, attempt_count,
                    created_at, updated_at
                ) VALUES (
                    'effect', 1, 'fresh-run', 'request', 'board', 'ticket', 'task', 'task',
                    'ticket', 't3_thread', 'cleanup_pending', 1, '', ''
                );",
            )
            .await
            .unwrap();
        let request = request();
        let tx = database.begin().await.unwrap();
        insert(&tx, &request, "prepared").await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            settle_fresh_board_chat_move(&database, &request)
                .await
                .unwrap(),
            FreshBoardChatMoveState::Pending
        );
        assert_eq!(
            refuse_fresh_board_chat_move_before_launch(&database, &request, "unusable")
                .await
                .unwrap(),
            FreshBoardChatMoveState::Pending
        );
        let mut next = request.clone();
        next.operation_id = uuid::Uuid::new_v4();
        next.destination.run_id = "explicit-new-run".into();
        let tx = database.begin().await.unwrap();
        assert!(insert(&tx, &next, "prepared").await.is_err());
        tx.rollback().await.unwrap();
        database
            .execute_unprepared("UPDATE runs_launch_effects SET state = 'failed'")
            .await
            .unwrap();
        for _ in 0..2 {
            assert_eq!(
                settle_fresh_board_chat_move(&database, &request)
                    .await
                    .unwrap(),
                FreshBoardChatMoveState::Failed
            );
        }
        let tx = database.begin().await.unwrap();
        insert(&tx, &next, "prepared").await.unwrap();
        tx.commit().await.unwrap();
    }
}

//! Durable Runs settlement after the Move coordinator verifies the exact
//! destination. The remote identity is provenance, independent of the
//! installation-local Resume relationship.

use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, Condition, ConnectionTrait,
    DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter, SqliteTransactionMode,
    TransactionOptions, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    persistence::{
        chat_run_end::reject_pending_chat_steps_in, record_chat_cleanup_in, EndOfLifeOrigin,
    },
    work_item_id_forms, RunsPersistenceError, RunsPersistenceErrorCode, RunsServices, TerminalFact,
    TerminalOutcome,
};
use ticketry_entities::{
    agent_run, BoardChatMoveReceiptActiveModel, BoardChatMoveReceiptColumn,
    BoardChatMoveReceiptEntity,
};

mod destination;
mod fresh;
mod fresh_authority;
mod schema;
pub(crate) use destination::matches_stage;
pub use destination::{prepare_board_chat_continuation, publish_board_chat_continuation};
pub use fresh::{
    refuse_fresh_board_chat_move_before_launch, settle_fresh_board_chat_move, FreshBoardChatMove,
    FreshBoardChatMoveState,
};
pub(crate) use fresh_authority::start_refusal;
pub use schema::{install, AUTHORITY_MIGRATION_ID, REFUSAL_MIGRATION_ID};

pub(crate) const PREPARED_SCOPE: &str = "board_move_pending";
pub(crate) const PREPARED_STATUS: &str = "board_move_prepared";

pub const MIGRATION_ID: &str = "20261210-0087-board-chat-move-receipts";

/// The exact Board Mac, run and T3 thread on one side of a confirmed Move.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardChatMoveEndpoint {
    pub mac_id: String,
    pub run_id: String,
    pub environment_id: String,
    pub thread_id: String,
}

/// The verified destination continues this source conversation and role.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardChatMove {
    pub operation_id: Uuid,
    pub issue_id: String,
    pub source: BoardChatMoveEndpoint,
    pub destination: BoardChatMoveEndpoint,
    pub workflow_chat: bool,
}

/// Read a local Move receipt even after the original chat finishes or leaves.
pub async fn board_chat_move_receipt(
    database: &impl ConnectionTrait,
    operation_id: Uuid,
) -> Result<Option<BoardChatMove>, RunsPersistenceError> {
    let receipt = BoardChatMoveReceiptEntity::find_by_id(operation_id.to_string())
        .one(database)
        .await?;
    Ok(receipt
        .filter(|row| row.phase == "settled")
        .map(|row| as_movement(operation_id, row)))
}

pub(crate) fn as_movement(
    operation_id: Uuid,
    row: <BoardChatMoveReceiptEntity as EntityTrait>::Model,
) -> BoardChatMove {
    BoardChatMove {
        operation_id,
        issue_id: row.issue_id,
        source: BoardChatMoveEndpoint {
            mac_id: row.source_mac_id,
            run_id: row.source_run_id,
            environment_id: row.source_environment_id,
            thread_id: row.source_thread_id,
        },
        destination: BoardChatMoveEndpoint {
            mac_id: row.destination_mac_id,
            run_id: row.destination_run_id,
            environment_id: row.destination_environment_id,
            thread_id: row.destination_thread_id,
        },
        workflow_chat: row.workflow_chat,
    }
}

/// Settle the exact local source after the destination has been confirmed.
/// The terminal fact, outbox, cleanup and receipt commit together. The
/// ordinary chat cleanup releases the source tools and preserves the thread.
/// An independently ended run records provenance while keeping its outcome.
pub async fn finish_source_board_chat_move(
    database: &DatabaseConnection,
    movement: &BoardChatMove,
    requester: (&str, &str),
    source_idle: bool,
) -> Result<(), RunsPersistenceError> {
    validate(movement)?;
    let tx = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    let Some(run) = verify_source(&tx, movement).await? else {
        tx.rollback().await?;
        return Ok(());
    };
    if run.ended_at.is_some() || run.closed_at.is_some() {
        insert(&tx, movement, "settled").await?;
        tx.commit().await?;
        return Ok(());
    }
    verify_source_authority(&tx, movement, requester).await?;
    if !source_idle {
        return Err(RunsPersistenceError::new(
            RunsPersistenceErrorCode::PreviousRunUnconfirmed,
            "The original chat is not confirmed idle.",
        ));
    }
    insert(&tx, movement, "settled").await?;
    let runs = RunsServices::new(database.clone());
    let lifecycle = runs.lifecycle();
    let fact = lifecycle
        .apply_terminal_fact_in_attributed(
            &tx,
            TerminalFact {
                agent_run_id: movement.source.run_id.clone(),
                outcome: TerminalOutcome::Moved,
                occurred_at: chrono::Utc::now().to_rfc3339(),
                exit_code: None,
            },
            EndOfLifeOrigin::BoardMove,
        )
        .await?;
    if !fact.applied {
        return Err(conflict());
    }
    reject_pending_chat_steps_in(&tx, &movement.source.run_id).await?;
    record_chat_cleanup_in(&tx, &movement.source.run_id).await?;
    tx.commit().await?;
    lifecycle.events().wake_committed();
    Ok(())
}

/// None means the exact receipt already committed.
async fn verify_source(
    tx: &DatabaseTransaction,
    movement: &BoardChatMove,
) -> Result<Option<agent_run::Model>, RunsPersistenceError> {
    let local = &movement.source;
    if ticketry_settings::local_board_mac_id(tx).await?.as_deref() != Some(local.mac_id.as_str()) {
        return Err(conflict());
    }
    if let Some(saved) = board_chat_move_receipt(tx, movement.operation_id).await? {
        return if saved == *movement {
            Ok(None)
        } else {
            Err(conflict())
        };
    }
    let run = agent_run::Entity::find_by_id(&local.run_id)
        .one(tx)
        .await?
        .ok_or_else(conflict)?;
    if run.scope != "task"
        || run.host != "t3_thread"
        || !work_item_id_forms(&movement.issue_id).contains(&run.issue_id)
        || run.t3_environment_id.as_deref() != Some(local.environment_id.as_str())
        || run.t3_thread_id.as_deref() != Some(local.thread_id.as_str())
        || run.workflow_chat != movement.workflow_chat
    {
        return Err(conflict());
    }
    let duplicate = BoardChatMoveReceiptEntity::find()
        .filter(BoardChatMoveReceiptColumn::Phase.ne("failed"))
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(BoardChatMoveReceiptColumn::SourceMacId.eq(&movement.source.mac_id))
                        .add(BoardChatMoveReceiptColumn::SourceRunId.eq(&movement.source.run_id)),
                )
                .add(
                    Condition::all()
                        .add(
                            BoardChatMoveReceiptColumn::DestinationMacId
                                .eq(&movement.destination.mac_id),
                        )
                        .add(
                            BoardChatMoveReceiptColumn::DestinationRunId
                                .eq(&movement.destination.run_id),
                        ),
                ),
        )
        .one(tx)
        .await?;
    if duplicate.is_some() {
        return Err(conflict());
    }
    Ok(Some(run))
}

async fn verify_source_authority(
    tx: &DatabaseTransaction,
    movement: &BoardChatMove,
    (requester_mac, requester_person): (&str, &str),
) -> Result<(), RunsPersistenceError> {
    let source = ticketry_settings::board_actor_for_mac(tx, &movement.source.mac_id).await?;
    let destination =
        ticketry_settings::board_actor_for_mac(tx, &movement.destination.mac_id).await?;
    let requester = match (source.as_ref(), destination.as_ref()) {
        (Some(source), Some(_)) if source.mac_id == requester_mac => Some(source),
        (Some(_), Some(destination)) if destination.mac_id == requester_mac => Some(destination),
        _ => None,
    };
    if requester
        .is_none_or(|actor| !work_item_id_forms(requester_person).contains(&actor.person_id))
        || ticketry_settings::has_departed(tx, &movement.source.mac_id).await?
        || ticketry_settings::has_departed(tx, &movement.destination.mac_id).await?
    {
        return Err(RunsPersistenceError::new(
            RunsPersistenceErrorCode::Unauthorized,
            "The Board authorization for retiring the original chat has changed.",
        ));
    }
    Ok(())
}

/// A moved terminal fact must have the locally staged source receipt. Other
/// lifecycle writers can never create a Move by passing a terminal outcome.
pub(crate) async fn has_source_receipt(
    tx: &DatabaseTransaction,
    run_id: &str,
) -> Result<bool, RunsPersistenceError> {
    let Some(local) = ticketry_settings::local_board_mac_id(tx).await? else {
        return Ok(false);
    };
    Ok(BoardChatMoveReceiptEntity::find()
        .filter(BoardChatMoveReceiptColumn::SourceMacId.eq(local))
        .filter(BoardChatMoveReceiptColumn::SourceRunId.eq(run_id))
        .one(tx)
        .await?
        .is_some())
}

async fn insert(
    tx: &DatabaseTransaction,
    movement: &BoardChatMove,
    phase: &str,
) -> Result<(), RunsPersistenceError> {
    receipt_model(movement, phase).insert(tx).await?;
    Ok(())
}

fn receipt_model(movement: &BoardChatMove, phase: &str) -> BoardChatMoveReceiptActiveModel {
    BoardChatMoveReceiptActiveModel {
        operation_id: Set(movement.operation_id.to_string()),
        issue_id: Set(movement.issue_id.clone()),
        source_mac_id: Set(movement.source.mac_id.clone()),
        source_run_id: Set(movement.source.run_id.clone()),
        source_environment_id: Set(movement.source.environment_id.clone()),
        source_thread_id: Set(movement.source.thread_id.clone()),
        destination_mac_id: Set(movement.destination.mac_id.clone()),
        destination_run_id: Set(movement.destination.run_id.clone()),
        destination_environment_id: Set(movement.destination.environment_id.clone()),
        destination_thread_id: Set(movement.destination.thread_id.clone()),
        workflow_chat: Set(movement.workflow_chat),
        phase: Set(phase.to_owned()),
        ..Default::default()
    }
}

fn validate(movement: &BoardChatMove) -> Result<(), RunsPersistenceError> {
    let identities = [
        movement.issue_id.as_str(),
        &movement.source.mac_id,
        &movement.source.run_id,
        &movement.source.environment_id,
        &movement.source.thread_id,
        &movement.destination.mac_id,
        &movement.destination.run_id,
        &movement.destination.environment_id,
        &movement.destination.thread_id,
    ];
    if movement.operation_id.is_nil()
        || movement.source.mac_id == movement.destination.mac_id
        || identities.iter().any(|identity| {
            identity.is_empty() || identity.len() > 128 || identity.chars().any(char::is_control)
        })
    {
        return Err(conflict());
    }
    Ok(())
}

fn conflict() -> RunsPersistenceError {
    RunsPersistenceError::new(
        RunsPersistenceErrorCode::Conflict,
        "The confirmed Board Move does not match the local chat or its recorded continuation.",
    )
}

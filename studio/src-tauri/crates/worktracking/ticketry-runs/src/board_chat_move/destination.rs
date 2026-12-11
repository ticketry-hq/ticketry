use std::path::Path;

use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection,
    DatabaseTransaction, DbBackend, EntityTrait, IntoActiveModel, QueryFilter,
    SqliteTransactionMode, Statement, TransactionOptions, TransactionTrait,
};
use serde_json::json;
use ticketry_entities::{agent_run, issue, BoardChatMoveReceiptEntity};

use crate::{
    run_holding_in, work_item_id_forms, NewStatusEvent, RunsPersistenceError, RunsServices,
};

use super::{
    as_movement, conflict, insert, validate, BoardChatMove, PREPARED_SCOPE, PREPARED_STATUS,
};

/// Allocate the precise local continuation for a verified provider binding.
/// Staged runs are inactive and their construction emits no status event.
pub async fn prepare_board_chat_continuation(
    database: &DatabaseConnection,
    movement: &BoardChatMove,
    local_worktree: &Path,
) -> Result<(), RunsPersistenceError> {
    validate(movement)?;
    let cwd = local_worktree
        .to_str()
        .filter(|_| local_worktree.is_absolute())
        .ok_or_else(conflict)?;
    let tx = begin(database).await?;
    verify_owner(&tx, movement).await?;
    let run_id = &movement.destination.run_id;
    if let Some(receipt) = BoardChatMoveReceiptEntity::find_by_id(movement.operation_id.to_string())
        .one(&tx)
        .await?
    {
        let prepared = receipt.phase == "prepared";
        if as_movement(movement.operation_id, receipt) != *movement {
            return Err(conflict());
        }
        let run = agent_run::Entity::find_by_id(run_id)
            .one(&tx)
            .await?
            .ok_or_else(conflict)?;
        if run.cwd.as_deref() != Some(cwd) || (prepared && !matches_stage(&run, movement)) {
            return Err(conflict());
        }
        tx.rollback().await?;
        return Ok(());
    }
    let item = issue::Entity::find()
        .filter(issue::Column::Id.is_in(work_item_id_forms(&movement.issue_id)))
        .one(&tx)
        .await?
        .ok_or_else(conflict)?;
    let source = tx.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT issue_id, host, workflow_chat, agent, launch_model, t3_environment_id, t3_thread_id
         FROM board_run_presence WHERE board_mac_id = ? AND run_id = ?",
        [movement.source.mac_id.clone().into(), movement.source.run_id.clone().into()],
    )).await?;
    let (agent, model) = if let Some(source) = source {
        let issue_id: String = source.try_get("", "issue_id")?;
        let host: String = source.try_get("", "host")?;
        let workflow_chat: bool = source.try_get("", "workflow_chat")?;
        let environment: Option<String> = source.try_get("", "t3_environment_id")?;
        let thread: Option<String> = source.try_get("", "t3_thread_id")?;
        if !work_item_id_forms(&movement.issue_id).contains(&issue_id)
            || host != "t3_thread"
            || workflow_chat != movement.workflow_chat
            || environment
                .as_deref()
                .is_some_and(|id| id != movement.source.environment_id)
            || thread
                .as_deref()
                .is_some_and(|id| id != movement.source.thread_id)
        {
            return Err(conflict());
        }
        (
            source.try_get("", "agent")?,
            source.try_get("", "launch_model")?,
        )
    } else {
        (None, None)
    };
    let now = crate::format_timestamp(chrono::Utc::now());
    insert(&tx, movement, "prepared").await?;
    agent_run::ActiveModel {
        id: Set(run_id.clone()),
        issue_id: Set(item.id),
        agent: Set(agent),
        status: Set(PREPARED_STATUS.into()),
        started_at: Set(now.clone()),
        ended_at: Set(Some(now.clone())),
        closed_at: Set(Some(now)),
        cwd: Set(Some(cwd.to_owned())),
        scope: Set(PREPARED_SCOPE.into()),
        launch_model: Set(model),
        launch_unattended: Set(false),
        host: Set("t3_thread".into()),
        t3_environment_id: Set(Some(movement.destination.environment_id.clone())),
        t3_thread_id: Set(Some(movement.destination.thread_id.clone())),
        workflow_chat: Set(movement.workflow_chat),
        ..Default::default()
    }
    .insert(&tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Publish a continuation after the adapter verified its imported tool binding.
pub async fn publish_board_chat_continuation(
    database: &DatabaseConnection,
    movement: &BoardChatMove,
) -> Result<(), RunsPersistenceError> {
    validate(movement)?;
    let tx = begin(database).await?;
    verify_owner(&tx, movement).await?;
    let receipt = BoardChatMoveReceiptEntity::find_by_id(movement.operation_id.to_string())
        .one(&tx)
        .await?
        .ok_or_else(conflict)?;
    let settled = receipt.phase == "settled";
    if as_movement(movement.operation_id, receipt.clone()) != *movement {
        return Err(conflict());
    }
    if settled {
        tx.rollback().await?;
        return Ok(());
    }
    let run_id = &movement.destination.run_id;
    let run = agent_run::Entity::find_by_id(run_id)
        .one(&tx)
        .await?
        .ok_or_else(conflict)?;
    if !matches_stage(&run, movement)
        || tx
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM t3_run_servers WHERE agent_run_id = ? AND registered_at IS NOT NULL
           AND removed_at IS NULL AND tombstone = 0",
                [run_id.clone().into()],
            ))
            .await?
            .is_none()
    {
        return Err(conflict());
    }
    let item = issue::Entity::find_by_id(&run.issue_id)
        .one(&tx)
        .await?
        .ok_or_else(conflict)?;
    let now = crate::format_timestamp(chrono::Utc::now());
    let mut active = run.into_active_model();
    active.scope = Set("task".into());
    active.status = Set("running".into());
    active.ended_at = Set(None);
    active.closed_at = Set(None);
    active.started_at = Set(now.clone());
    active.lifecycle_state = Set(Some("idle".into()));
    active.lifecycle_updated_at = Set(Some(now.clone()));
    active.update(&tx).await?;
    let mut receipt = receipt.into_active_model();
    receipt.phase = Set("settled".into());
    receipt.update(&tx).await?;
    let runs = RunsServices::new(database.clone());
    let events = runs.lifecycle().events();
    let holding = run_holding_in(&tx, run_id, &now).await?;
    events.append(&tx, NewStatusEvent {
        event_id: &uuid::Uuid::new_v4().simple().to_string(),
        project_id: &item.project_id,
        event_kind: "agent_run.lifecycle",
        payload_version: 1,
        subject_kind: "agent_run",
        subject_id: run_id,
        agent_run_id: Some(run_id),
        work_item_id: Some(&item.id),
        automation_attempt_id: None,
        payload: &json!({"agentRunId": run_id, "state": "idle", "occurredAt": now, "run": holding}),
    }).await?;
    tx.commit().await?;
    events.wake_committed();
    Ok(())
}

pub(crate) fn matches_stage(run: &agent_run::Model, movement: &BoardChatMove) -> bool {
    run.scope == PREPARED_SCOPE
        && run.status == PREPARED_STATUS
        && run.ended_at.is_some()
        && run.closed_at.is_some()
        && run.id == movement.destination.run_id
        && run.host == "t3_thread"
        && work_item_id_forms(&movement.issue_id).contains(&run.issue_id)
        && run.t3_environment_id.as_deref() == Some(movement.destination.environment_id.as_str())
        && run.t3_thread_id.as_deref() == Some(movement.destination.thread_id.as_str())
        && run.workflow_chat == movement.workflow_chat
}

async fn begin(database: &DatabaseConnection) -> Result<DatabaseTransaction, RunsPersistenceError> {
    Ok(database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?)
}

pub(super) async fn verify_owner(
    tx: &DatabaseTransaction,
    movement: &BoardChatMove,
) -> Result<(), RunsPersistenceError> {
    if ticketry_settings::local_board_mac_id(tx).await?.as_deref()
        != Some(movement.destination.mac_id.as_str())
        || ticketry_settings::local_board_actor(tx).await?.is_none()
        || ticketry_settings::board_actor_for_mac(tx, &movement.source.mac_id)
            .await?
            .is_none()
        || ticketry_settings::has_departed(tx, &movement.source.mac_id).await?
        || ticketry_settings::has_departed(tx, &movement.destination.mac_id).await?
    {
        return Err(conflict());
    }
    Ok(())
}

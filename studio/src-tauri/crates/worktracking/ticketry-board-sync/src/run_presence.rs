use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, DbErr, SqliteTransactionMode, Statement,
    TransactionOptions, TransactionTrait,
};

use crate::change::Change;

pub(crate) const TABLE: &str = "board_run_presence";

pub(crate) fn validate(change: &Change) -> Result<(), DbErr> {
    if change.table_name == TABLE
        && (!change.present || change.row["board_mac_id"].as_str() != Some(change.mac_id.as_str()))
    {
        return Err(DbErr::Custom(
            "Board run presence must be authored by its owner".into(),
        ));
    }
    Ok(())
}

pub async fn install_capture(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let available = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1
             WHERE EXISTS (SELECT 1 FROM sqlite_schema
                           WHERE type = 'trigger' AND name = 'board_sync_worktracker_issue_INSERT')
               AND EXISTS (SELECT 1 FROM sqlite_schema
                           WHERE type = 'table' AND name = 'board_run_presence')
               AND EXISTS (SELECT 1 FROM sqlite_schema
                           WHERE type = 'table' AND name = 'board_launch_receipts')",
        ))
        .await?
        .is_some();
    if !available {
        return Ok(());
    }

    // Copy only the observation, in the run's transaction. The first insert
    // records the initiating identity; subsequent ticks retain that identity.
    for operation in ["INSERT", "UPDATE"] {
        let name = format!("board_run_observe_{operation}");
        database.execute_unprepared(&format!(
            "DROP TRIGGER IF EXISTS {name};
             CREATE TRIGGER {name} AFTER {operation} ON agent_runs
             WHEN NEW.scope = 'task' AND EXISTS (
                SELECT 1 FROM board_sync_clock clock WHERE singleton = 1 AND applying = 0
                 AND NOT EXISTS (
                     SELECT 1 FROM board_mac_departures WHERE target_mac_id = clock.mac_id
                 )
             ) BEGIN
                INSERT INTO board_run_presence (
                    board_mac_id, run_id, issue_id, host, agent, launch_model, launch_state,
                    workflow_chat, started_at, updated_at, ended_at, closed_at, state, person_id, person_name,
                    mac_name, t3_environment_id, t3_thread_id
                )
                SELECT clock.mac_id, NEW.id, NEW.issue_id, NEW.host, NEW.agent,
                    NEW.launch_model, NEW.launch_state, NEW.workflow_chat, NEW.started_at,
                    COALESCE(NEW.ended_at, NEW.lifecycle_updated_at, NEW.started_at), NEW.ended_at, NEW.closed_at,
                    CASE WHEN NEW.ended_at IS NULL THEN COALESCE(NEW.lifecycle_state, 'unknown')
                         WHEN NEW.status = 'lost' THEN 'lost' ELSE 'exited' END,
                    COALESCE(receipt.person_id, person.id),
                    COALESCE(receipt.person_name, person.name),
                    mac.name, CASE WHEN NEW.host = 't3_thread' THEN NEW.t3_environment_id END,
                    CASE WHEN NEW.host = 't3_thread' THEN NEW.t3_thread_id END
                FROM board_sync_clock clock
                LEFT JOIN board_macs mac ON mac.id = clock.mac_id
                LEFT JOIN board_people person ON person.id = mac.person_id
                LEFT JOIN board_launch_receipts receipt ON receipt.run_id = NEW.id
                WHERE clock.singleton = 1
                ON CONFLICT (board_mac_id, run_id) DO UPDATE SET
                    launch_state = excluded.launch_state,
                    launch_model = excluded.launch_model,
                    agent = excluded.agent,
                    updated_at = excluded.updated_at,
                    ended_at = excluded.ended_at,
                    closed_at = excluded.closed_at,
                    state = excluded.state,
                    t3_environment_id = excluded.t3_environment_id,
                    t3_thread_id = excluded.t3_thread_id;
             END;"
        )).await?;
    }
    repair_move_roles(database).await
}

async fn repair_move_roles(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM pragma_table_info('board_chat_move_receipts')
             WHERE name = 'launch_request_id' AND EXISTS (
                 SELECT 1 FROM sqlite_schema WHERE type = 'trigger'
                  AND name = 'board_sync_board_run_presence_UPDATE'
             )",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(());
    }

    // Older Move preparation set the local run's role after its first Board
    // observation. Republishing the exact settled local destination repairs
    // that observation through the normal owner-authored Board capture.
    database
        .execute_unprepared(
            "UPDATE board_run_presence AS presence
             SET workflow_chat = receipt.workflow_chat
             FROM board_chat_move_receipts receipt
             JOIN agent_runs run ON run.id = receipt.destination_run_id
             JOIN board_sync_clock clock ON clock.singleton = 1 AND clock.applying = 0
             WHERE receipt.phase = 'settled' AND receipt.launch_request_id IS NOT NULL
               AND presence.board_mac_id = clock.mac_id
               AND receipt.destination_mac_id = clock.mac_id
               AND NOT EXISTS (
                   SELECT 1 FROM board_mac_departures WHERE target_mac_id = clock.mac_id
               )
               AND presence.run_id = run.id AND presence.issue_id = run.issue_id
               AND run.scope = 'task' AND run.host = 't3_thread' AND presence.host = run.host
               AND run.t3_environment_id = receipt.destination_environment_id
               AND run.t3_thread_id = receipt.destination_thread_id
               AND presence.t3_environment_id = run.t3_environment_id
               AND presence.t3_thread_id = run.t3_thread_id
               AND run.workflow_chat = receipt.workflow_chat
               AND presence.workflow_chat <> receipt.workflow_chat",
        )
        .await?;
    Ok(())
}

/// Publish last-known status when an authenticated link owner loses this peer.
pub async fn mark_peer_unreachable(
    database: &DatabaseConnection,
    events: &ticketry_runs::StatusEventRepository,
    peer_mac: &str,
) -> Result<(), DbErr> {
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    ticketry_runs::mark_board_run_reachability_in(&transaction, events, peer_mac, None).await?;
    transaction.commit().await?;
    events.wake_committed();
    Ok(())
}

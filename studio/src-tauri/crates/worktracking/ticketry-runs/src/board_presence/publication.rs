use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};
use serde_json::json;

use crate::{NewStatusEvent, StatusEventRepository};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BoardPeerLaunchStatus {
    pub reachable: bool,
    pub accepts_remote_launches: Option<bool>,
}

pub async fn peer_launch_status(
    database: &impl ConnectionTrait,
    peer_mac: &str,
) -> Result<Option<BoardPeerLaunchStatus>, DbErr> {
    if !super::installed(database).await? {
        return Ok(None);
    }
    database.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT reachable, accepts_remote_launches FROM board_run_reachability WHERE board_mac_id = ?",
        [peer_mac.into()],
    )).await?.map(|row| Ok(BoardPeerLaunchStatus {
        reachable: row.try_get("", "reachable")?,
        accepts_remote_launches: row.try_get("", "accepts_remote_launches")?,
    })).transpose()
}

pub async fn mark_reachable_in(
    transaction: &DatabaseTransaction,
    events: &StatusEventRepository,
    peer_mac: &str,
    consent: Option<bool>,
) -> Result<(), DbErr> {
    if !super::installed(transaction).await? {
        return Ok(());
    }
    let reachable = consent.is_some();
    let previous = peer_launch_status(transaction, peer_mac).await?;
    transaction.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_run_reachability (board_mac_id, reachable, accepts_remote_launches)
         VALUES (?, ?, ?)
         ON CONFLICT (board_mac_id) DO UPDATE SET reachable = excluded.reachable,
         accepts_remote_launches = COALESCE(excluded.accepts_remote_launches, accepts_remote_launches)
         WHERE reachable != excluded.reachable OR (
           excluded.accepts_remote_launches IS NOT NULL AND accepts_remote_launches IS NOT excluded.accepts_remote_launches
         )",
        [peer_mac.into(), reachable.into(), consent.into()],
    )).await?;
    if previous.is_some_and(|peer| peer.reachable) != reachable {
        publish(transaction, events, peer_mac, None).await?;
    }
    Ok(())
}

pub async fn publish(
    transaction: &DatabaseTransaction,
    events: &StatusEventRepository,
    owner_mac: &str,
    run_id: Option<&str>,
) -> Result<(), DbErr> {
    for (run, ended) in super::projection::peer_observations(transaction, owner_mac, run_id).await?
    {
        let id = uuid::Uuid::new_v4().simple().to_string();
        // Remote ended chat history exists only as a board observation. It
        // stays in the same holding until its owner closes its tab. One without
        // a ticket, a conversation, is only shown while it runs.
        let terminal =
            ended && (run.host == "terminal" || run.closed_at.is_some() || run.task_id.is_none());
        events
            .append(
                transaction,
                NewStatusEvent {
                    event_id: &id,
                    project_id: &run.project_id,
                    event_kind: if terminal {
                        "agent_run.terminal"
                    } else {
                        "agent_run.lifecycle"
                    },
                    payload_version: 1,
                    subject_kind: "agent_run",
                    subject_id: &run.agent_run_id,
                    agent_run_id: Some(&run.agent_run_id),
                    automation_attempt_id: None,
                    work_item_id: run.task_id.as_deref(),
                    payload: &json!({
                        "agentRunId": run.agent_run_id,
                        "state": run.state,
                        "effectiveState": run.effective_state,
                        "occurredAt": run.updated_at,
                        "run": run,
                    }),
                },
            )
            .await
            .map_err(|error| DbErr::Custom(error.to_string()))?;
    }
    Ok(())
}

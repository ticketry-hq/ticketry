//! Live Workflow chat observations from local Runs and replicated presence.
use sea_orm::{ColumnTrait, ConnectionTrait, DbBackend, DbErr, QueryFilter, Statement};
use serde::{Deserialize, Serialize};
use ticketry_entities::agent_run;
use ticketry_settings::BoardActor;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BoardWorkflowRun {
    pub owner_id: String,
    pub owner_name: String,
    pub run_id: String,
    pub started_at: String,
    pub agent: Option<String>,
}

pub async fn board_workflow_runs(
    database: &impl ConnectionTrait,
    issue_id: &str,
    local: &BoardActor,
) -> Result<Vec<BoardWorkflowRun>, DbErr> {
    let forms = crate::work_item_id_forms(issue_id);
    let mut runs = crate::live_workflow_runs()
        .filter(agent_run::Column::IssueId.is_in(forms.clone()))
        .filter(agent_run::Column::Host.eq(crate::RunHostKind::T3_THREAD))
        .filter(agent_run::Column::ClosedAt.is_null())
        .all(database)
        .await?
        .into_iter()
        .map(|run| BoardWorkflowRun {
            owner_id: local.mac_id.clone(),
            owner_name: local.mac_name.clone(),
            run_id: run.id,
            started_at: run.started_at,
            agent: run.agent,
        })
        .collect::<Vec<_>>();
    let [public, compact] = forms;
    let owners = database.query_all_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT board_mac_id, COALESCE(mac_name, board_mac_id) AS name, run_id, agent, started_at
         FROM board_run_presence
         WHERE board_mac_id != ? AND issue_id IN (?, ?) AND workflow_chat = 1
           AND host = 't3_thread' AND ended_at IS NULL AND closed_at IS NULL
           AND NOT EXISTS (
                SELECT 1 FROM board_workflow_end_receipts receipt
                WHERE receipt.owner_id = board_run_presence.board_mac_id
                  AND receipt.run_id = board_run_presence.run_id
           )",
        [local.mac_id.clone().into(), public.into(), compact.into()],
    )).await?;
    for owner in owners {
        let owner_id: String = owner.try_get("", "board_mac_id")?;
        if ticketry_settings::has_departed(database, &owner_id).await? {
            continue;
        }
        runs.push(BoardWorkflowRun {
            owner_id,
            owner_name: owner.try_get("", "name")?,
            run_id: owner.try_get("", "run_id")?,
            started_at: owner.try_get("", "started_at")?,
            agent: owner.try_get("", "agent")?,
        });
    }
    runs.sort_by(|a, b| {
        (&a.started_at, &a.owner_id, &a.run_id).cmp(&(&b.started_at, &b.owner_id, &b.run_id))
    });
    Ok(runs)
}

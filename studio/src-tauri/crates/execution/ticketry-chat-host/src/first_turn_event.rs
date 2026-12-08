//! The `agent_run.lifecycle` event the first-turn check appends when it
//! sets or clears `ticketry_mcp_unreached`, so a status listener sees the
//! change. It repeats the run's lifecycle state; only `attentionReason`
//! differs.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};
use serde_json::json;
use ticketry_runs::{run_holding_in, NewStatusEvent, RunsPersistenceError, RunsServices};

/// Appends the event inside `transaction`; a run without a Work Item row
/// appends nothing. The caller commits and wakes listeners.
pub(super) async fn append(
    runs: &RunsServices,
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
    attention_reason: Option<&str>,
) -> Result<bool, RunsPersistenceError> {
    let Some(row) = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT r.lifecycle_state, r.launch_state, r.launch_model, r.issue_id, i.project_id
             FROM agent_runs r JOIN worktracker_issue i ON i.id = r.issue_id
             WHERE r.id = ?",
            [agent_run_id.into()],
        ))
        .await?
    else {
        return Ok(false);
    };
    let state: Option<String> = row.try_get("", "lifecycle_state")?;
    let state = state.unwrap_or_else(|| "unknown".to_owned());
    let issue_id: String = row.try_get("", "issue_id")?;
    let project_id: String = row.try_get("", "project_id")?;
    let now = chrono::Utc::now().to_rfc3339();
    let holding = run_holding_in(transaction, agent_run_id, &now).await?;
    let effective_state = holding
        .as_ref()
        .map(|holding| holding.effective_state.clone())
        .unwrap_or_else(|| state.clone());
    let payload = json!({
        "agentRunId": agent_run_id,
        "state": state,
        "effectiveState": effective_state,
        "occurredAt": now,
        "providerSessionCaptured": false,
        "run": holding,
        "launchState": row.try_get::<Option<String>>("", "launch_state")?,
        "launchModel": row.try_get::<Option<String>>("", "launch_model")?,
        "attentionReason": attention_reason,
    });
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    runs.lifecycle()
        .events()
        .append(
            transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id: &project_id,
                event_kind: "agent_run.lifecycle",
                payload_version: 1,
                subject_kind: "agent_run",
                subject_id: agent_run_id,
                agent_run_id: Some(agent_run_id),
                automation_attempt_id: None,
                work_item_id: Some(&issue_id),
                payload: &payload,
            },
        )
        .await?;
    Ok(true)
}

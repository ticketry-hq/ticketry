use chrono::{Duration, Utc};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use std::collections::HashMap;

use ticketry_entities::session;

use super::entities::agent_run;
use super::work_item_scope::{self, HoldingScope};
use super::{
    timestamp, AgentRunHolding, QueryProjectionService, RunHostKind, RunsPersistenceError,
    RunsPersistenceErrorCode,
};

const STALL_AFTER_SECONDS: i64 = 60;

struct HoldingRow {
    id: String,
    issue_id: String,
    project_id: String,
    issue_type: String,
    module_id: String,
    agent: Option<String>,
    scope: String,
    workflow_chat: bool,
    started_at: String,
    status: String,
    ended_at: Option<String>,
    lifecycle_state: Option<String>,
    lifecycle_updated_at: Option<String>,
    provider_session_id: Option<String>,
    launch_state: Option<String>,
    launch_model: Option<String>,
    attention_reason: Option<String>,
    stage_skill_availability: Option<String>,
    host: String,
    outside_activity_at: Option<String>,
    closed_at: Option<String>,
    output_sequence: i64,
    last_output_at: Option<String>,
}

impl QueryProjectionService {
    pub async fn run_holdings(
        &self,
        project_id: &str,
        task_id: Option<&str>,
    ) -> Result<Vec<AgentRunHolding>, RunsPersistenceError> {
        self.run_holdings_at(project_id, task_id, &timestamp::format(Utc::now()))
            .await
    }

    /// The live holding: runs that have not ended. An already-ended run is
    /// read through its WorkItem instead, so there is one server-side source
    /// for ended runs and no calendar cutoff anywhere.
    ///
    /// The partition is `ended_at`, the same fact the WorkItem ended-runs read
    /// selects on (`endedAt: { is_null: false }`), so every run is carried by
    /// exactly one of the two sources. A run whose agent reported `error` or
    /// `session_end` while its process is still alive has no `ended_at`, stays
    /// live here, and is not silently lost between the two reads.
    pub async fn run_holdings_at(
        &self,
        project_id: &str,
        task_id: Option<&str>,
        now: &str,
    ) -> Result<Vec<AgentRunHolding>, RunsPersistenceError> {
        run_holdings_on(self.database(), project_id, task_id, now).await
    }
}

async fn run_holdings_on(
    database: &impl ConnectionTrait,
    project_id: &str,
    task_id: Option<&str>,
    now: &str,
) -> Result<Vec<AgentRunHolding>, RunsPersistenceError> {
    let now = timestamp::parse(now)?;
    let project_id = database_uuid(project_id);
    let task_id = task_id.map(database_uuid);
    let issue_ids =
        work_item_scope::ids_for_project(database, &project_id, task_id.as_deref()).await?;
    if issue_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = agent_run::Entity::find()
        .filter(agent_run::Column::IssueId.is_in(issue_ids))
        .filter(agent_run::Column::Scope.ne("docchat"))
        .filter(agent_run::Column::Scope.ne("exec"))
        .all(database)
        .await?;
    let terminal_rows = session::Entity::find()
        .filter(session::Column::AgentRunId.is_in(rows.iter().map(|run| run.id.clone())))
        .all(database)
        .await?
        .into_iter()
        .map(|row| (row.agent_run_id.clone(), row))
        .collect::<HashMap<_, _>>();
    let scopes = work_item_scope::holding_scopes(
        database,
        rows.iter().map(|run| run.issue_id.clone()).collect(),
    )
    .await?
    .into_iter()
    .map(|scope| (scope.id.clone(), scope))
    .collect::<HashMap<_, _>>();
    let mut holdings = rows
        .into_iter()
        .filter_map(|run| {
            let scope = scopes.get(&run.issue_id)?;
            let terminal = terminal_rows.get(&run.id);
            Some(holding_row(run, scope, terminal))
        })
        .map(|row| project(row, now))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|holding| holding.ended_at.is_none())
        .map(|holding| holding.value)
        .collect::<Vec<_>>();
    let remote = crate::board_presence::projection::live_holdings(
        database, &project_id, task_id.as_deref(), &mut holdings,
    ).await?;
    holdings.extend(remote);
    holdings.sort_by(|left, right| {
        right
            .updated_at
            .cmp(&left.updated_at)
            .then_with(|| right.agent_run_id.cmp(&left.agent_run_id))
    });
    Ok(holdings)
}

/// Build an event projection through the same mapper the snapshot uses.
pub async fn run_holding_in(
    database: &impl ConnectionTrait,
    agent_run_id: &str,
    now: &str,
) -> Result<Option<AgentRunHolding>, RunsPersistenceError> {
    let Some(run) = agent_run::Entity::find_by_id(agent_run_id)
        .one(database)
        .await?
    else {
        return Ok(None);
    };
    if run.scope == "docchat" {
        return Ok(None);
    }
    let Some(scope) = work_item_scope::holding_scopes(database, vec![run.issue_id.clone()])
        .await?
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    let terminal = session::Entity::find_by_id(agent_run_id)
        .one(database)
        .await?;
    let mut holding = project(
        holding_row(run, &scope, terminal.as_ref()), timestamp::parse(now)?,
    )?.value;
    holding.board_location = crate::board_presence::projection::local_location(database, agent_run_id).await?;
    Ok(Some(holding))
}

struct ProjectedHolding {
    value: AgentRunHolding,
    ended_at: Option<String>,
}

fn project(
    row: HoldingRow,
    now: chrono::DateTime<Utc>,
) -> Result<ProjectedHolding, RunsPersistenceError> {
    let started = history_timestamp(&row.started_at)?;
    let lifecycle = row
        .lifecycle_updated_at
        .as_deref()
        .map(history_timestamp)
        .transpose()?;
    let ended = row.ended_at.as_deref().map(history_timestamp).transpose()?;
    let output = row
        .last_output_at
        .as_deref()
        .map(history_timestamp)
        .transpose()?;
    let updated = [Some(started), lifecycle, output, ended]
        .into_iter()
        .flatten()
        .max()
        .expect("started timestamp is present");
    let state = if row.ended_at.is_some() {
        if row.status == "lost" {
            "lost"
        } else {
            "exited"
        }
        .to_owned()
    } else {
        row.lifecycle_state.unwrap_or_else(|| "unknown".to_owned())
    };
    // A chat run has no terminal output to fall silent; its liveness comes
    // from the chat host, so it is never stalled whatever session row exists.
    let chat_run = row.host == RunHostKind::T3_THREAD;
    let effective_state = if !chat_run
        && !matches!(
            state.as_str(),
            "needs_input" | "permission_required" | "exited" | "lost" | "error"
        )
        && output.is_some_and(|observed| now - observed >= Duration::seconds(STALL_AFTER_SECONDS))
    {
        "stalled".to_owned()
    } else {
        state.clone()
    };
    Ok(ProjectedHolding {
        value: AgentRunHolding {
            agent_run_id: row.id,
            project_id: canonical_uuid(&row.project_id),
            task_id: (row.issue_type == "task").then(|| canonical_uuid(&row.issue_id)),
            module_id: canonical_uuid(&row.module_id),
            agent: row.agent,
            scope: row.scope,
            workflow_chat: row.workflow_chat,
            started_at: timestamp::format(started),
            state,
            effective_state,
            updated_at: timestamp::format(updated),
            provider_session_id: row.provider_session_id,
            launch_state: row.launch_state,
            launch_model: row.launch_model,
            attention_reason: row.attention_reason,
            stage_skill_availability: row.stage_skill_availability,
            host: row.host,
            outside_activity_at: row.outside_activity_at,
            closed_at: row.closed_at,
            board_location: None,
            output_sequence: row.output_sequence,
            // Published normalized: the stored baseline may be a zone-less SQLite
            // `datetime`, and clients re-derive the stall deadline from it.
            last_output_at: output.map(timestamp::format),
        },
        ended_at: row.ended_at,
    })
}

fn history_timestamp(value: &str) -> Result<chrono::DateTime<Utc>, RunsPersistenceError> {
    timestamp::parse(value).map_err(|_| {
        RunsPersistenceError::new(
            RunsPersistenceErrorCode::InvalidHistory,
            "Stored Agent Run history contains an invalid timestamp.",
        )
    })
}

fn holding_row(
    run: agent_run::Model,
    issue: &HoldingScope,
    terminal: Option<&session::Model>,
) -> HoldingRow {
    HoldingRow {
        id: run.id,
        issue_id: run.issue_id,
        project_id: issue.project_id.clone(),
        issue_type: issue.issue_type.clone(),
        module_id: issue.module_id.clone().unwrap_or_else(|| issue.id.clone()),
        agent: run.agent,
        scope: run.scope,
        workflow_chat: run.workflow_chat,
        started_at: run.started_at,
        status: run.status,
        ended_at: run.ended_at,
        lifecycle_state: run.lifecycle_state,
        lifecycle_updated_at: run.lifecycle_updated_at,
        provider_session_id: run.provider_session_id,
        launch_state: run.launch_state,
        launch_model: run.launch_model,
        attention_reason: run.attention_reason,
        stage_skill_availability: run.stage_skill_availability,
        host: run.host,
        outside_activity_at: run.t3_outside_activity_at,
        closed_at: run.closed_at,
        output_sequence: terminal.map(|row| row.output_sequence).unwrap_or(0),
        last_output_at: terminal.and_then(|row| row.last_output_at.clone()),
    }
}

fn database_uuid(value: &str) -> String {
    uuid::Uuid::parse_str(value)
        .map(|identifier| identifier.simple().to_string())
        .unwrap_or_else(|_| value.to_owned())
}

fn canonical_uuid(value: &str) -> String {
    uuid::Uuid::parse_str(value)
        .map(|identifier| identifier.hyphenated().to_string())
        .unwrap_or_else(|_| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{project, HoldingRow, RunHostKind};

    fn row(host: RunHostKind) -> HoldingRow {
        HoldingRow {
            id: "run-1".to_owned(),
            issue_id: "issue-1".to_owned(),
            project_id: "project-1".to_owned(),
            issue_type: "task".to_owned(),
            module_id: "module-1".to_owned(),
            agent: Some("codex".to_owned()),
            scope: "task".to_owned(),
            workflow_chat: true,
            started_at: "2026-01-01T00:00:00Z".to_owned(),
            status: "running".to_owned(),
            ended_at: None,
            lifecycle_state: Some("running".to_owned()),
            lifecycle_updated_at: Some("2026-01-01T00:00:00Z".to_owned()),
            provider_session_id: None,
            launch_state: None,
            launch_model: None,
            attention_reason: None,
            stage_skill_availability: None,
            host: host.as_str().to_owned(),
            outside_activity_at: None,
            closed_at: None,
            output_sequence: 1,
            last_output_at: Some("2026-01-01T00:00:00Z".to_owned()),
        }
    }

    #[test]
    fn queries_never_stall_a_chat_run_and_still_stall_a_silent_terminal() {
        let now = super::timestamp::parse("2026-01-02T00:00:00Z").unwrap();
        let chat = project(row(RunHostKind::T3Thread), now).unwrap().value;
        assert_eq!(chat.effective_state, "running");
        assert_eq!(chat.host, "t3_thread");
        let mut without_session = row(RunHostKind::T3Thread);
        without_session.last_output_at = None;
        without_session.output_sequence = 0;
        assert_eq!(
            project(without_session, now).unwrap().value.effective_state,
            "running"
        );
        let terminal = project(row(RunHostKind::Terminal), now).unwrap().value;
        assert_eq!(terminal.effective_state, "stalled");
    }
}

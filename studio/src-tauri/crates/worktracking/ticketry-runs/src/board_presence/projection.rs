use sea_orm::{ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement, Value};

use crate::persistence::{AgentRunHolding, BoardRunLocation, RunsPersistenceError};

const SELECT: &str = "SELECT p.*, i.project_id, i.module_id, i.type AS issue_type,
                             COALESCE(r.reachable, 0) AS reachable
                      FROM board_run_presence p
                      JOIN worktracker_issue i ON i.id = p.issue_id
                      LEFT JOIN board_run_reachability r ON r.board_mac_id = p.board_mac_id";

#[derive(FromQueryResult)]
struct Observation {
    board_mac_id: String,
    run_id: String,
    issue_id: String,
    project_id: String,
    module_id: Option<String>,
    issue_type: String,
    host: String,
    agent: Option<String>,
    launch_model: Option<String>,
    launch_state: Option<String>,
    workflow_chat: bool,
    started_at: String,
    updated_at: String,
    ended_at: Option<String>,
    closed_at: Option<String>,
    state: String,
    person_id: Option<String>,
    person_name: Option<String>,
    mac_name: Option<String>,
    t3_environment_id: Option<String>,
    t3_thread_id: Option<String>,
    reachable: bool,
}

impl Observation {
    fn location(&self, remote: bool) -> BoardRunLocation {
        BoardRunLocation {
            mac_id: self.board_mac_id.clone(),
            mac_name: self
                .mac_name
                .clone()
                .unwrap_or_else(|| self.board_mac_id.clone()),
            person_id: self.person_id.clone(),
            person_name: self.person_name.clone(),
            source_run_id: self.run_id.clone(),
            remote,
            last_known: remote && !self.reachable,
            t3_environment_id: self.t3_environment_id.clone(),
            t3_thread_id: self.t3_thread_id.clone(),
        }
    }

    fn remote_holding(self) -> AgentRunHolding {
        let location = self.location(true);
        let module_id = self.module_id.as_deref().unwrap_or(&self.issue_id);
        AgentRunHolding {
            agent_run_id: format!("board:{}:{}", self.board_mac_id, self.run_id),
            project_id: canonical_id(&self.project_id),
            task_id: (self.issue_type == "task").then(|| canonical_id(&self.issue_id)),
            module_id: canonical_id(module_id),
            host: self.host,
            scope: "task".into(),
            agent: self.agent,
            launch_model: self.launch_model,
            launch_state: self.launch_state,
            workflow_chat: self.workflow_chat,
            started_at: crate::normalize_timestamp(&self.started_at).unwrap_or(self.started_at),
            updated_at: crate::normalize_timestamp(&self.updated_at).unwrap_or(self.updated_at),
            state: self.state.clone(),
            effective_state: self.state,
            provider_session_id: None,
            output_sequence: 0,
            last_output_at: None,
            attention_reason: None,
            stage_skill_availability: None,
            outside_activity_at: None,
            closed_at: self.closed_at,
            board_location: Some(location),
        }
    }
}

fn canonical_id(id: &str) -> String {
    uuid::Uuid::parse_str(id)
        .map(|value| value.to_string())
        .unwrap_or_else(|_| id.to_owned())
}

async fn query(
    database: &impl ConnectionTrait,
    predicate: &str,
    values: Vec<Value>,
) -> Result<Vec<Observation>, DbErr> {
    if !super::installed(database).await? {
        return Ok(Vec::new());
    }
    Observation::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        format!("{SELECT} WHERE {predicate}"),
        values,
    ))
    .all(database)
    .await
}

pub(crate) async fn live_holdings(
    database: &impl ConnectionTrait,
    project_id: &str,
    issue_id: Option<&str>,
    local: &mut [AgentRunHolding],
) -> Result<Vec<AgentRunHolding>, RunsPersistenceError> {
    let Some(mac) = ticketry_settings::local_board_mac_id(database).await? else {
        return Ok(Vec::new());
    };
    // Another Mac's ended ticket chat stays beside the ticket until it is closed
    // there. Its ended conversations are its own to list.
    let mut remote = Vec::new();
    for row in query(database,
        "i.project_id = ? AND (? IS NULL OR i.id = ?) AND (p.ended_at IS NULL OR (p.host = 't3_thread' AND p.closed_at IS NULL AND i.type = 'task'))",
        vec![project_id.into(), issue_id.into(), issue_id.into()],
    ).await? {
        if row.board_mac_id == mac {
            if let Some(run) = local.iter_mut().find(|run| run.agent_run_id == row.run_id) {
                run.board_location = Some(row.location(false));
            }
        } else {
            remote.push(row.remote_holding());
        }
    }
    Ok(remote)
}

pub(crate) async fn local_location(
    database: &impl ConnectionTrait,
    run_id: &str,
) -> Result<Option<BoardRunLocation>, DbErr> {
    let Some(mac) = ticketry_settings::local_board_mac_id(database).await? else {
        return Ok(None);
    };
    Ok(query(
        database,
        "p.board_mac_id = ? AND p.run_id = ?",
        vec![mac.into(), run_id.into()],
    )
    .await?
    .into_iter()
    .next()
    .map(|row| row.location(false)))
}

pub(super) async fn peer_observations(
    database: &impl ConnectionTrait,
    mac: &str,
    run_id: Option<&str>,
) -> Result<Vec<(AgentRunHolding, bool)>, DbErr> {
    Ok(query(
        database,
        "p.board_mac_id = ? AND ((? IS NULL AND p.ended_at IS NULL) OR p.run_id = ?)",
        vec![mac.into(), run_id.into(), run_id.into()],
    )
    .await?
    .into_iter()
    .map(|row| {
        let ended = row.ended_at.is_some();
        (row.remote_holding(), ended)
    })
    .collect())
}

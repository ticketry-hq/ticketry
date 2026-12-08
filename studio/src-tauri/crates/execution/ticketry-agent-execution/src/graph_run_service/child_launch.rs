//! Launching one Graph Run child on the campaign's host (D-9, D-11).
//!
//! The campaign's claim row commits in the same transaction as the launch on
//! either host: a terminal child joins it through the Terminal Launch
//! preparation, a chat child pairs it with the chat host's journal rows
//! (`prepare_chat_ticket` with the claim). A child is only selected when it
//! has no live work, so there is no incumbent to end. Stage pipelines (core)
//! and shell-first pipelines stay on the terminal host.

use sea_orm::DatabaseConnection;

use ticketry_launch::{CreateTerminalSession, TerminalLaunchError};
use ticketry_runs::RunHostKind;
use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::LaunchPolicyDecision;

use super::claim::CampaignClaim;
use super::pipeline::shell_first;
use super::GraphRunServiceError;
use crate::execution::launched_run::LaunchedRun;

/// Why a child did not launch: its preparation was refused (the caller may
/// find another launch took the child), or a later step failed.
pub(super) enum ChildLaunchFailure {
    Prepare(TerminalLaunchError),
    Graph(GraphRunServiceError),
}

impl From<GraphRunServiceError> for ChildLaunchFailure {
    fn from(error: GraphRunServiceError) -> Self {
        Self::Graph(error)
    }
}

/// The campaign host a stored snapshot names; one written before Phase 3
/// names none and launches on the terminal.
pub(super) fn campaign_host(stored: Option<&str>) -> RunHostKind {
    stored
        .and_then(RunHostKind::parse)
        .unwrap_or(RunHostKind::Terminal)
}

/// Prepares and starts one child on `host`. Runtime settlement is
/// status-driven: once preparation commits, a start error does not erase
/// the accepted child.
pub(super) async fn launch_child(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    claim: &CampaignClaim<'_>,
    child_decision: &LaunchPolicyDecision,
    mut request: CreateTerminalSession,
    host: RunHostKind,
) -> Result<LaunchedRun, ChildLaunchFailure> {
    let pipeline = child_decision.pipeline.is_some();
    if shell_first(child_decision) {
        request.prompt = None;
    }
    if host == RunHostKind::T3Thread && !pipeline {
        let prepared = terminal_launch
            .prepare_chat_ticket(request, child_decision, Some(claim))
            .await
            .map_err(ChildLaunchFailure::Prepare)?;
        let launched = LaunchedRun {
            agent_run_id: prepared.agent_run_id.clone(),
            provider: Some(child_decision.provider.clone()),
            host: RunHostKind::T3Thread,
        };
        // Only a refused start is an error; recovery sends or settles the
        // rest under the held lease.
        let _ = terminal_launch.start_chat_ticket(prepared).await;
        return Ok(launched);
    }
    request.host = Some(RunHostKind::Terminal);
    let accepted = terminal_launch
        .prepare_with_participant(request, claim)
        .await
        .map_err(ChildLaunchFailure::Prepare)?;
    let launched = LaunchedRun {
        agent_run_id: accepted.agent_run_id.clone(),
        provider: Some(child_decision.provider.clone()),
        host: RunHostKind::Terminal,
    };
    let pipeline_run_id = super::pipeline::adopt_pipeline(
        database,
        terminal_launch,
        child_decision,
        &accepted.agent_run_id,
    )
    .await?;
    let _ = terminal_launch.execute_accepted(accepted).await;
    super::pipeline::start_shell_first(database, terminal_launch, child_decision, pipeline_run_id)
        .await?;
    Ok(launched)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_without_a_host_launches_on_the_terminal() {
        assert_eq!(campaign_host(None), RunHostKind::Terminal);
        assert_eq!(campaign_host(Some("garbage")), RunHostKind::Terminal);
        assert_eq!(campaign_host(Some("t3_thread")), RunHostKind::T3Thread);
    }
}

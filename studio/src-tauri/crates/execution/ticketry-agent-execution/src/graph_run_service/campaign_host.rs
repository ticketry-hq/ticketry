//! The host a new campaign's children run on (D-9, D-33), fixed before the
//! first Graph Run write.
//!
//! The stored default while a chat host is installed, else a terminal. A
//! Chat default the host cannot take now is kept, so each child's
//! preparation refuses it with `chat_host_unavailable` rather than silently
//! running elsewhere. A campaign its children could never run on Chat is
//! settled here instead: a stage pipeline stays on the terminal, and
//! material the chat host cannot run, or a root folder that is not a Git
//! checkout on a branch, refuses the press before anything is written, so a
//! `t3_thread` campaign is never stored for it.

use sea_orm::DatabaseConnection;
use ticketry_launch::{
    admit_chat_ticket, chat_ticket_checkout, resolve_ticket_host, LaunchAuthorityErrorCode,
};
use ticketry_runs::RunHostKind;
use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::LaunchPolicyDecision;

use super::{GraphRunServiceError, GraphRunServiceErrorCode};

pub(super) async fn campaign_host(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    decision: &LaunchPolicyDecision,
    root_id: &str,
) -> Result<RunHostKind, GraphRunServiceError> {
    let settings = ticketry_settings::load_instant_launch_settings(database).await?;
    let choice = decision.host.as_deref().and_then(RunHostKind::parse);
    let host = resolve_ticket_host(choice, &settings, terminal_launch.chat_host(), None)
        .unwrap_or(RunHostKind::T3Thread);
    if host != RunHostKind::T3Thread {
        return Ok(host);
    }
    if decision.pipeline.is_some() {
        return Ok(RunHostKind::Terminal);
    }
    admit_chat_ticket(
        database,
        &decision.provider,
        decision.model.as_deref(),
        decision.reasoning.as_deref(),
        decision.profile.as_deref(),
        decision.picked,
    )
    .await
    .map_err(|error| {
        let code = match error.code {
            LaunchAuthorityErrorCode::ChatProviderUnsupported => "chat_provider_unsupported",
            LaunchAuthorityErrorCode::ChatProfileUnsupported => "chat_profile_unsupported",
            _ => "launch_context_incomplete",
        };
        GraphRunServiceError::new(
            GraphRunServiceErrorCode::LaunchPolicy,
            code,
            error.to_string(),
        )
    })?;
    chat_ticket_checkout(
        database,
        &decision.project_id,
        &decision.module_link.module_id,
        root_id,
    )
    .await?;
    Ok(host)
}

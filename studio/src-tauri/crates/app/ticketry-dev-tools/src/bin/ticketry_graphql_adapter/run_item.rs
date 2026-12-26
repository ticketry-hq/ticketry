//! Browser development's Run item while the adapter runs a chat host: the
//! twin of the desktop's `desktop_launch_default_coding_agent` command.
//!
//! `terminal_session_create` cannot carry this run: it returns a terminal
//! session row, and launch authority stamps every launch through it a
//! terminal. This route runs the same Rust path as the desktop (policy, the
//! chat host check, the recorded decision, delivery), so with no host chosen
//! the run goes where Run now, auto-start and graph runs would send it (D-9).
//! A refusal answers its stable code, which the frontend maps to copy.

use axum::{
    extract::{Json, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Router,
};
use sea_orm::DatabaseConnection;
use serde::Deserialize;
use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};

/// Where the browser posts a Run item.
pub(super) const RUN_ITEM_PATH: &str = "/run-item";

/// What a Run item needs: the command pool and the launch service holding
/// the adapter's chat host slot.
#[derive(Clone)]
pub(super) struct RunItemRoute {
    pub(super) database: DatabaseConnection,
    pub(super) terminal_launch: TerminalLaunchService,
    pub(super) cleanup: TerminalCleanupService,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RunItemRequest {
    issue_id: String,
    /// A person's choice ("Run in terminal" after a refusal); absent, Rust
    /// resolves the host.
    host: Option<String>,
    chat_environment_id: Option<String>,
    choice: Option<ticketry_settings::LaunchChoice>,
    note: Option<String>,
    #[serde(default)]
    just_chat: bool,
}

/// The Run item route, mergeable into the adapter's router.
pub(super) fn routes<S>(route: RunItemRoute) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(RUN_ITEM_PATH, post(run_item))
        .with_state(route)
}

async fn run_item(
    State(route): State<RunItemRoute>,
    headers: HeaderMap,
    Json(request): Json<RunItemRequest>,
) -> Response {
    if let Err(reason) = super::local_request_gate(&headers) {
        return (StatusCode::FORBIDDEN, reason).into_response();
    }
    let host = match request.host.as_deref().map(RunHostKind::parse) {
        None => None,
        Some(Some(host)) => Some(host),
        Some(None) => return refused("launch_host_invalid"),
    };
    match ticketry_agent_execution::launch_run_item(
        &route.database,
        &route.terminal_launch,
        &route.cleanup,
        ticketry_agent_execution::RunItemRequest {
            issue_id: request.issue_id,
            host,
            chat_environment_id: request.chat_environment_id,
            pick: ticketry_work_management::LaunchPick {
                choice: request.choice,
                note: request.note,
                just_chat: request.just_chat,
                here: true,
            },
            ..Default::default()
        },
    )
    .await
    {
        Ok(run) => Json(serde_json::json!({ "agent_run_id": run.agent_run_id })).into_response(),
        Err(code) => refused(&code),
    }
}

fn refused(code: &str) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({ "code": code })),
    )
        .into_response()
}

//! Find live input-capable agent sessions and deliver composed prompts.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};

use ticketry_entities::session;
use ticketry_launch::{provider_contract, Provider};
use ticketry_terminal::TmuxAdapter;
use ticketry_terminal::{
    DeliveryTimings, PromptDelivery, PromptDeliveryError, PromptDeliveryTmux, TmuxPromptDelivery,
};

const HANDOFF_READINESS_TIMEOUT_SECONDS_ENV: &str = "TICKETRY_HANDOFF_READINESS_TIMEOUT_SECONDS";

/// A live input-capable session, and the provider whose composer
/// contract governs typed delivery into it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LiveAgentSession {
    pub agent_run_id: String,
    pub provider: Provider,
}

/// The work item's newest live, input-capable task session, if it has one.
///
/// Open rows are checked against tmux newest first. If none verifies, the
/// newest durable candidate still blocks a fresh spawn. Delivery then records
/// the verification failure for an explicit retry instead of guessing that the
/// existing agent is gone.
pub(crate) async fn for_work_item(
    database: &DatabaseConnection,
    task_id: &str,
) -> Result<Option<LiveAgentSession>, sea_orm::DbErr> {
    let candidates = open_sessions(database, task_id)
        .await?
        .into_iter()
        .filter_map(input_capable)
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(None);
    }
    // Runtime verification shells out to tmux, so it never runs on the async
    // executor. If every verification fails, preserve the newest durable
    // candidate. Delivery will report a retryable failure through its own
    // verification instead of treating uncertainty as permission to spawn a
    // second agent.
    let fallback = candidates.first().cloned();
    Ok(
        tokio::task::spawn_blocking(move || candidates.into_iter().find(runtime_is_live))
            .await
            .ok()
            .flatten()
            .or(fallback),
    )
}

/// Find this run's open input-capable task session without selecting a
/// different run. Delivery still verifies the runtime before typing.
#[allow(dead_code)] // The stage-pipeline caller is introduced after this prefactor.
pub(crate) async fn for_agent_run(
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<Option<LiveAgentSession>, sea_orm::DbErr> {
    Ok(session::Entity::find_by_id(agent_run_id)
        .filter(session::Column::Scope.eq("task"))
        .filter(session::Column::TerminatedAt.is_null())
        .filter(session::Column::RuntimeCleanupPending.eq(false))
        .one(database)
        .await?
        .and_then(input_capable))
}

/// Deliver a prompt after the caller's fallible preparation completes.
/// The hook can persist a delivery marker; a refusal prevents all typing.
pub(crate) async fn deliver<F, Fut>(
    live: &LiveAgentSession,
    prompt: String,
    about_to_type: F,
) -> Result<(), String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    about_to_type().await?;
    let provider = live.provider;
    let run_id = live.agent_run_id.clone();
    tokio::task::spawn_blocking(move || {
        let mut delivery = PromptDelivery::with_timings(
            TmuxPromptDelivery::discover()?,
            DeliveryTimings::handoff(configured_readiness_timeout()),
        );
        submit_destination(&mut delivery, provider, &run_id, &prompt)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())
}

fn configured_readiness_timeout() -> Option<std::time::Duration> {
    std::env::var(HANDOFF_READINESS_TIMEOUT_SECONDS_ENV)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .map(std::time::Duration::from_secs)
}

fn submit_destination<T: PromptDeliveryTmux>(
    delivery: &mut PromptDelivery<T>,
    provider: Provider,
    run_id: &str,
    prompt: &str,
) -> Result<(), PromptDeliveryError> {
    delivery.submit(provider, run_id, prompt)
}

/// Open input-capable session candidates for the work item, newest first.
pub(crate) async fn open_sessions(
    database: &DatabaseConnection,
    task_id: &str,
) -> Result<Vec<session::Model>, sea_orm::DbErr> {
    task_sessions(database, task_id, false).await
}

pub(crate) async fn task_sessions(
    database: &DatabaseConnection,
    task_id: &str,
    include_cleanup_pending: bool,
) -> Result<Vec<session::Model>, sea_orm::DbErr> {
    let mut query = session::Entity::find()
        .filter(session::Column::TaskId.eq(compact(task_id)))
        .filter(session::Column::Scope.eq("task"))
        .filter(session::Column::TerminatedAt.is_null());
    if !include_cleanup_pending {
        query = query.filter(session::Column::RuntimeCleanupPending.eq(false));
    }
    query
        .order_by_desc(session::Column::CreatedAt)
        .order_by_desc(session::Column::AgentRunId)
        .all(database)
        .await
}

/// A session is input-capable when its provider publishes a ready-composer
/// marker. Without one the backend cannot tell that typed text landed, so such
/// a session is not a handoff target.
fn input_capable(row: session::Model) -> Option<LiveAgentSession> {
    live_agent(row.agent.as_deref(), row.agent_run_id)
}

fn live_agent(agent: Option<&str>, agent_run_id: String) -> Option<LiveAgentSession> {
    let provider = Provider::try_from(agent?).ok()?;
    provider_contract(provider).ready_composer_marker?;
    Some(LiveAgentSession {
        agent_run_id,
        provider,
    })
}

fn runtime_is_live(candidate: &LiveAgentSession) -> bool {
    TmuxAdapter::discover().is_ok_and(|adapter| {
        adapter
            .verify_prompt_session(&candidate.agent_run_id)
            .is_ok()
    })
}

/// Session rows store hyphenless work item identities; decisions carry the
/// canonical form.
fn compact(value: &str) -> String {
    value.replace('-', "")
}

#[cfg(test)]
mod delivery_tests;
#[cfg(test)]
mod session_lookup_tests;

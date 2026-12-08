//! Continue a work item's live session across a handoff edge.
//! Without an input-capable session, the caller falls back to a fresh launch.

use super::live_session_prompt_delivery;
pub(crate) use live_session_prompt_delivery::{task_sessions, LiveAgentSession};
use sea_orm::{DatabaseConnection, EntityTrait};
use ticketry_entities::agent_run;
use ticketry_launch::{ChatHostSlot, Delivery};
use ticketry_runs::RunHostKind;

pub(crate) async fn live_agent_session(
    database: &DatabaseConnection,
    task_id: &str,
) -> Result<Option<LiveAgentSession>, sea_orm::DbErr> {
    live_session_prompt_delivery::for_work_item(database, task_id).await
}

/// Delivers `prompt` to the live session. A terminal session is typed into
/// and answers `Sent` once typing succeeds. A chat run goes through the chat
/// host's keyed delivery: `key` (the root Automation Attempt, else the
/// decision) names one delivery for good, so a replay or a Retry child never
/// sends a second message. An error means nothing was sent.
pub(crate) async fn deliver(
    live: &LiveAgentSession,
    prompt: String,
    key: &str,
    chat: &ChatHostSlot,
) -> Result<Delivery, String> {
    match live.host {
        RunHostKind::Terminal => type_into(live, prompt).await.map(|()| Delivery::Sent),
        RunHostKind::T3Thread => {
            let host = chat
                .host()
                .ok_or_else(|| "chat_host_unavailable".to_owned())?;
            host.deliver(&live.agent_run_id, &prompt, key)
                .await
                .map_err(|error| error.to_string())
        }
    }
}

/// Types `prompt` into a terminal session.
pub(crate) async fn type_into(live: &LiveAgentSession, prompt: String) -> Result<(), String> {
    live_session_prompt_delivery::deliver(live, prompt, || async { Ok(()) }).await
}

/// Continue only in the checkout the destination now owns. Integrated child
/// runs retain their recorded CWD, even after launches resolve to an ancestor.
pub(crate) async fn live_agent_session_in_directory(
    database: &DatabaseConnection,
    task_id: &str,
    destination: Option<&str>,
) -> Result<Option<LiveAgentSession>, sea_orm::DbErr> {
    let Some(live) = live_agent_session(database, task_id).await? else {
        return Ok(None);
    };
    let recorded = agent_run::Entity::find_by_id(&live.agent_run_id)
        .one(database)
        .await?
        .and_then(|run| run.cwd);
    let directory = |value: Option<&str>| {
        value
            .filter(|path| !path.trim().is_empty())
            .and_then(|path| std::fs::canonicalize(path).ok())
            .filter(|path| path.is_dir())
    };
    Ok(
        match (directory(recorded.as_deref()), directory(destination)) {
            (Some(recorded), Some(destination)) if recorded == destination => Some(live),
            _ => None,
        },
    )
}

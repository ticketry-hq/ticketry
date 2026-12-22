//! Run item into the ticket's running chat (CDN-3634).
//!
//! When the ticket already has a live chat run in the folder its state
//! resolves to, a person's Run press sends the state's composed prompt into
//! that chat as its next message instead of ending it, unless the same
//! prompt already went to that chat since the ticket's most recent move.
//! "Already went" is read from the chat journal, which holds both a launch's
//! first message and every follow-up, so a chat started fresh in this state
//! and a move's handoff follow-up both count.
//!
//! Not taken (the Run starts a new run as before) when the person chose
//! **Run in terminal**, when no chat host is installed, when the decision
//! runs a stage pipeline, or when the live run is a terminal agent or a chat
//! in another folder. The state's agent and model are not applied to a
//! running chat, as with a move's handoff.

use chrono::{DateTime, Utc};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};

use ticketry_entities::transition_occurrence;
use ticketry_launch::ChatHostSlot;
use ticketry_runs::{chat_prompt_sent_since, work_item_id_forms, RunHostKind};
use ticketry_work_management::LaunchPolicyDecision;

use super::decision_prompt;
use super::handoff::{self, LiveAgentSession};

/// What a Run press does with the ticket's running chat.
pub(super) enum ChatFollowUp {
    /// Send the state's prompt into this chat.
    Send(LiveAgentSession),
    /// This chat already had the state's prompt since the latest move.
    AlreadySent(LiveAgentSession),
}

/// The follow-up a Run press owes the ticket's running chat, or `None` when
/// the press starts a new run as before.
pub(super) async fn plan(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    host: Option<RunHostKind>,
    decision: &LaunchPolicyDecision,
) -> Result<Option<ChatFollowUp>, String> {
    if host == Some(RunHostKind::Terminal) || chat.host().is_none() || runs_pipeline(decision) {
        return Ok(None);
    }
    // The cheap check first: most presses find no running chat and compose
    // nothing here.
    let live = handoff::live_agent_session(database, &decision.task_id)
        .await
        .map_err(|error| error.to_string())?;
    if !live.is_some_and(|live| live.host == RunHostKind::T3Thread) {
        return Ok(None);
    }
    let (paths, prompt) = decision_prompt::compose(database, decision).await?;
    let live = handoff::live_agent_session_in_directory(
        database,
        &decision.task_id,
        paths.working_directory.as_deref(),
    )
    .await
    .map_err(|error| error.to_string())?;
    let Some(live) = live.filter(|live| live.host == RunHostKind::T3Thread) else {
        return Ok(None);
    };
    let since = latest_move(database, &decision.task_id).await?;
    let sent = chat_prompt_sent_since(database, &live.agent_run_id, since, &prompt)
        .await
        .map_err(|error| error.to_string())?;
    Ok(Some(if sent {
        ChatFollowUp::AlreadySent(live)
    } else {
        ChatFollowUp::Send(live)
    }))
}

/// A stage pipeline owns its own runs, ahead of any handoff.
fn runs_pipeline(decision: &LaunchPolicyDecision) -> bool {
    decision.pipeline.is_some()
        && ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines)
}

/// When the ticket last moved, if it ever did. `committed_at` is UTC at
/// second precision; a message sent in the move's own second counts as after
/// it, which is what an auto-started chat's first message needs.
async fn latest_move(
    database: &DatabaseConnection,
    task_id: &str,
) -> Result<Option<DateTime<Utc>>, String> {
    Ok(transition_occurrence::Entity::find()
        .filter(transition_occurrence::Column::IssueId.is_in(work_item_id_forms(task_id)))
        .order_by_desc(transition_occurrence::Column::CommittedAt)
        .order_by_desc(transition_occurrence::Column::WorkItemRevision)
        .one(database)
        .await
        .map_err(|error| error.to_string())?
        .map(|occurrence| occurrence.committed_at.and_utc()))
}

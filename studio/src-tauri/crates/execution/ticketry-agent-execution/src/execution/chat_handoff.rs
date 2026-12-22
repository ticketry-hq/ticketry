//! A handoff edge continued in a live chat run (D-18, D-29).
//!
//! The destination prompt goes to the chat host under one key, the root
//! Automation Attempt, so a replayed decision and a Retry child both name
//! the same delivery and the thread receives one user message. The
//! decision is spent only once the host answers: `Sent` and `Rejected` mark
//! it delivered and settle the attempt; `InFlight` leaves both untouched and
//! the next reconciliation pass asks again with the same key. An error
//! before anything was journaled spends the decision and settles the
//! attempt, retryable only on a root attempt, as the terminal path does.
//!
//! An Interactive decision is a person's Run press into the ticket's running
//! chat (CDN-3634): it has no Automation Attempt, so its key is the decision,
//! and it is queued behind the turn in progress rather than waiting for idle.

use sea_orm::{DatabaseConnection, EntityTrait};
use ticketry_entities::automation_attempt;
use ticketry_launch::{ChatHostSlot, Delivery};
use ticketry_runs::{DeliveryMode, RunHostKind};
use ticketry_work_management::{mark_delivered, CallerScope, LaunchPolicyDecision};

use super::handoff::{self, LiveAgentSession};
use super::launch_delivery::{record_delivery_mode, settle_handoff_attempt};
use super::launched_run::LaunchedRun;

/// The code a Run press gets when the running chat refused its prompt.
pub(crate) const FOLLOW_UP_REJECTED: &str = "chat_follow_up_rejected";

/// The key a chat follow-up is delivered under: the root of the decision's
/// Automation Attempt (a Retry child shares its root's), else the decision.
pub(crate) async fn delivery_key(
    database: &DatabaseConnection,
    automation_attempt_id: Option<&str>,
    decision: &LaunchPolicyDecision,
) -> Result<String, String> {
    let Some(attempt_id) = automation_attempt_id else {
        return Ok(decision.decision_id.clone());
    };
    let stored = attempt_id.replace('-', "");
    let attempt = automation_attempt::Entity::find_by_id(&stored)
        .one(database)
        .await
        .map_err(|error| error.to_string())?;
    Ok(match attempt {
        Some(attempt) => attempt.root_attempt_id.unwrap_or(attempt.id),
        None => stored,
    })
}

/// Continues `decision` in the live chat run `live`.
pub(crate) async fn continue_in_chat(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    decision: &LaunchPolicyDecision,
    automation_attempt_id: Option<&str>,
    live: &LiveAgentSession,
    prompt: String,
) -> Result<LaunchedRun, String> {
    let key = delivery_key(database, automation_attempt_id, decision).await?;
    // A person's Run press (CDN-3634) must not wait for the agent's turn to
    // end: its prompt is queued behind it. A move waits for idle as before.
    let queue = decision.caller_scope == CallerScope::Interactive;
    let delivered = handoff::deliver(database, live, prompt, &key, chat, queue).await;
    let launched = LaunchedRun {
        agent_run_id: live.agent_run_id.clone(),
        provider: Some(decision.provider.clone()),
        host: RunHostKind::T3Thread,
    };
    if delivered == Ok(Delivery::InFlight) {
        return Ok(launched);
    }
    mark_delivered(database, &decision.decision_id)
        .await
        .map_err(|error| error.code().to_owned())?;
    let failure = match &delivered {
        Ok(Delivery::Sent) => {
            record_delivery_mode(database, automation_attempt_id, DeliveryMode::Continued).await?;
            None
        }
        Ok(_) => Some((
            "The chat host refused the destination prompt.".to_owned(),
            false,
        )),
        Err(error) => Some((error.clone(), decision.caller_scope != CallerScope::Retry)),
    };
    settle_handoff_attempt(
        database,
        automation_attempt_id,
        live,
        failure.as_ref().map(|(detail, _)| detail.as_str()),
        failure.as_ref().is_none_or(|(_, retryable)| *retryable),
    )
    .await?;
    let delivered = delivered?;
    if queue && delivered != Delivery::Sent {
        // A Run press reports the refusal to the person who pressed.
        return Err(FOLLOW_UP_REJECTED.to_owned());
    }
    Ok(launched)
}

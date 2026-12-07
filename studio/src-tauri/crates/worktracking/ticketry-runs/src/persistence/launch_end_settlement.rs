//! The in-transaction settlement of a launch whose run has ended.
//!
//! A launch nobody is sending is settled `failed` with
//! `run_ended_before_launch`, and its Automation Attempt with it, the way
//! `launch_outcome` settles a failure. A launch another owner holds under a
//! live lease is left alone: that owner is sending right now and settles it
//! at its next fence. This never extends or steals a lease, and it rejects no
//! journal rows (`chat_run_end` does).

use chrono::Utc;
use sea_orm::{ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter};
use serde_json::json;

use super::entities::launch_effect as launch_effect_entity;
use super::repositories::{launch_effect, StatusEventRepository};
use super::{attempt_commands, timestamp, AttemptOutcome, RunsPersistenceError};

pub(crate) const RUN_ENDED_CODE: &str = "run_ended_before_launch";
const RUN_ENDED_MESSAGE: &str = "The run ended before its launch was sent.";

/// What the end did to the run's unsettled launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndedLaunch {
    /// The run has no unsettled launch.
    None,
    /// The launch was settled failed with `run_ended_before_launch`.
    Settled,
    /// Another owner holds a live lease; it settles the launch at its fence.
    LeftToHolder,
}

pub(crate) async fn settle_for_ended_run_in(
    transaction: &DatabaseTransaction,
    events: &StatusEventRepository,
    agent_run_id: &str,
    lease_owner: Option<&str>,
) -> Result<EndedLaunch, RunsPersistenceError> {
    let Some(effect) = launch_effect_entity::Entity::find()
        .filter(launch_effect_entity::Column::AgentRunId.eq(agent_run_id))
        .filter(launch_effect_entity::Column::State.is_in(["prepared", "leased"]))
        .one(transaction)
        .await?
        .map(launch_effect)
    else {
        return Ok(EndedLaunch::None);
    };
    let now = timestamp::database_format(Utc::now());
    let settles = match effect.state.as_str() {
        "prepared" => true,
        _ => {
            let expired = effect
                .lease_expires_at
                .as_deref()
                .is_none_or(|expires| expires <= now.as_str());
            expired || (lease_owner.is_some() && effect.lease_owner.as_deref() == lease_owner)
        }
    };
    if !settles {
        return Ok(EndedLaunch::LeftToHolder);
    }
    super::launch_outcome::fail(
        transaction,
        &effect.effect_id,
        RUN_ENDED_CODE,
        RUN_ENDED_MESSAGE,
        true,
        None,
        &now,
    )
    .await?;
    if let Some(attempt_id) = effect.automation_attempt_id.as_deref() {
        attempt_commands::record_outcome_in(
            transaction,
            events,
            attempt_id,
            AttemptOutcome::Failed {
                error: RUN_ENDED_MESSAGE.to_owned(),
                failure: json!({ "code": RUN_ENDED_CODE, "cleanupPending": false }),
                retryable: false,
            },
        )
        .await?;
    }
    Ok(EndedLaunch::Settled)
}

//! Starting an automatic run on the Mac its ticket or stage is set to.
//!
//! This Mac keeps the decision and its Automation Attempt; the other Mac owns
//! the run. The decision is the request's identity there, so a lost answer is
//! asked again without starting a second run.

use sea_orm::DatabaseConnection;
use ticketry_runs::{AttemptOutcome, RunsServices};
use ticketry_work_management::{
    mark_delivered, CallerScope, LaunchPolicyDecision, NotStartedOnMac, PickedLaunchSlot,
};

use crate::execution::launch_delivery::automation_attempt_id;

pub(super) async fn deliver(
    database: &DatabaseConnection,
    picked: &PickedLaunchSlot,
    decision: &LaunchPolicyDecision,
) -> Result<(), String> {
    let launches = picked
        .installed()
        .ok_or("the other Mac cannot be reached from here")?;
    let outcome = match launches.start_on_mac(decision).await {
        Ok(started) => AttemptOutcome::Succeeded {
            agent: decision.provider.clone(),
            agent_run_id: started.agent_run_id,
        },
        // Left undelivered: the next pass asks again.
        Err(NotStartedOnMac::AskAgain(reason)) => return Err(reason),
        Err(NotStartedOnMac::Refused { code, message }) => AttemptOutcome::Failed {
            error: message.clone(),
            failure: serde_json::json!({ "code": code, "detail": message }),
            retryable: decision.caller_scope != CallerScope::Retry,
        },
    };
    let attempt = automation_attempt_id(database, decision).await?;
    mark_delivered(database, &decision.decision_id)
        .await
        .map_err(|error| error.code().to_owned())?;
    let Some(attempt) = attempt else {
        return Ok(());
    };
    RunsServices::new(database.clone())
        .attempts()
        .record_outcome(&attempt, outcome)
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}

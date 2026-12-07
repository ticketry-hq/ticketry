//! Settling a chat launch's effect under its lease.
//!
//! A started launch records its first turn as begun, stamped no later than
//! T3's own record of the thread, so every later event the watcher maps is
//! ordered after it, and no earlier than the run's own `starting` stamp, so
//! the fact is never discarded as stale. A failed launch is a settled failure; its cleanup is
//! confirmed only when no T3 run of it is left active.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sea_orm::{DatabaseTransaction, EntityTrait};
use serde_json::{json, Value};
use ticketry_entities::agent_run;
use ticketry_launch::RunHostError;
use ticketry_runs::{
    LaunchEffectRecord, LaunchOutcome, LaunchSettlementParticipant, LifecycleFact,
    LifecycleService, RunsPersistenceError, RunsPersistenceErrorCode, RunsServices,
};

pub(crate) struct ChatSettlement {
    lifecycle: LifecycleService,
    occurred_at: String,
}

/// The earlier of now and T3's `created_at`, as RFC 3339.
pub(crate) fn started_at(created_at: Option<&str>) -> String {
    let now = Utc::now();
    let host = created_at
        .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
        .map(|time| time.with_timezone(&Utc));
    host.filter(|time| *time < now).unwrap_or(now).to_rfc3339()
}

fn parse_stamp(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .map(|time| time.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|time| time.and_utc())
        })
}

/// `occurred_at`, or the run's current lifecycle stamp when that is later.
pub(crate) fn not_before(occurred_at: &str, lifecycle_updated_at: Option<&str>) -> String {
    match (parse_stamp(occurred_at), lifecycle_updated_at) {
        (Some(occurred), Some(stored))
            if parse_stamp(stored).is_some_and(|stored| stored > occurred) =>
        {
            stored.to_owned()
        }
        _ => occurred_at.to_owned(),
    }
}

#[async_trait]
impl LaunchSettlementParticipant for ChatSettlement {
    async fn settle_applied_in(
        &self,
        transaction: &DatabaseTransaction,
        effect: &LaunchEffectRecord,
        _settled_at: &str,
        _runtime_evidence: &Value,
    ) -> Result<(), RunsPersistenceError> {
        let stored = agent_run::Entity::find_by_id(&effect.agent_run_id)
            .one(transaction)
            .await
            .map_err(|error| {
                RunsPersistenceError::new(RunsPersistenceErrorCode::Storage, error.to_string())
            })?
            .and_then(|run| run.lifecycle_updated_at);
        self.lifecycle
            .apply_lifecycle_fact_in(
                transaction,
                LifecycleFact {
                    agent_run_id: effect.agent_run_id.clone(),
                    kind: "turn_start".to_owned(),
                    occurred_at: not_before(&self.occurred_at, stored.as_deref()),
                    provider_session_id: None,
                },
            )
            .await?;
        Ok(())
    }
}

fn storage(error: RunsPersistenceError) -> RunHostError {
    RunHostError::Storage {
        message: error.to_string(),
    }
}

/// Settles the effect as started in `thread_id`.
pub(crate) async fn settle_started(
    runs: &RunsServices,
    effect_id: &str,
    lease_owner: &str,
    thread_id: &str,
    created_at: Option<&str>,
    adopted: bool,
) -> Result<(), RunHostError> {
    let settlement = ChatSettlement {
        lifecycle: runs.lifecycle().clone(),
        occurred_at: started_at(created_at),
    };
    runs.effects()
        .record_outcome_with(
            effect_id,
            lease_owner,
            LaunchOutcome::Applied {
                runtime_evidence: json!({"t3ThreadId": thread_id, "adopted": adopted}),
            },
            &settlement,
        )
        .await
        .map(|_| ())
        .map_err(storage)
}

/// Settles the effect as a failure the user sees with `message`.
pub(crate) async fn settle_failed(
    runs: &RunsServices,
    effect_id: &str,
    lease_owner: &str,
    code: &str,
    message: &str,
    cleanup_confirmed: bool,
) -> Result<(), RunHostError> {
    runs.effects()
        .record_outcome(
            effect_id,
            lease_owner,
            LaunchOutcome::Failed {
                code: code.to_owned(),
                message: message.to_owned(),
                retryable: false,
                cleanup_confirmed,
            },
        )
        .await
        .map(|_| ())
        .map_err(storage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_is_never_later_than_the_host_record() {
        let earlier = "2026-12-07T10:45:01.391Z";
        assert_eq!(
            DateTime::parse_from_rfc3339(&started_at(Some(earlier))).unwrap(),
            DateTime::parse_from_rfc3339(earlier).unwrap()
        );
        let later = (Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
        assert!(started_at(Some(&later)) < later);
        assert!(started_at(None) <= Utc::now().to_rfc3339());
    }

    #[test]
    fn the_start_is_never_earlier_than_the_runs_own_stamp() {
        let host = "2026-12-07T10:00:00+00:00";
        assert_eq!(
            not_before(host, Some("2026-12-07 10:00:05.5")),
            "2026-12-07 10:00:05.5"
        );
        assert_eq!(not_before(host, Some("2026-12-07 09:00:00")), host);
        assert_eq!(not_before(host, None), host);
    }
}

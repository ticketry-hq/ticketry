use sea_orm::EntityTrait;
use serde_json::json;

use ticketry_entities::{automation_attempt, launch_effect, launch_material, session};
use ticketry_runs::{BoardLaunchStartRefusal, ClaimedLaunch, LaunchOutcome, RunHostKind};

use super::settlement::SessionSettlement;
use super::{
    TerminalLaunchBoundary, TerminalLaunchCheckpoint, TerminalLaunchService,
    TerminalRuntimeObservation, VerifiedTerminalRuntime,
};
use ticketry_launch::{TerminalLaunchError, TerminalLaunchErrorCode};

pub(super) const LEASE_SECONDS: i64 = 120;
const RECOVERY_BATCH: u64 = 200;

impl TerminalLaunchService {
    pub(super) async fn execute(
        &self,
        material: launch_material::Model,
    ) -> Result<session::Model, TerminalLaunchError> {
        let started = std::time::Instant::now();
        let log = ticketry_diagnostics::process_file_log();
        let mut details = json!({
            "agentRunId": material.agent_run_id,
            "effectId": material.effect_id,
        });
        let _ = log.record(
            "terminal",
            "info",
            "launch-execution-started",
            details.clone(),
        );
        let result = self.execute_inner(material).await;
        details["elapsedMs"] = json!(started.elapsed().as_millis());
        let level = match &result {
            Ok(_) => "info",
            Err(error) => {
                details["errorCode"] = json!(error.code_str());
                details["error"] = json!(error.to_string());
                "error"
            }
        };
        details["succeeded"] = json!(result.is_ok());
        let _ = log.record("terminal", level, "launch-execution-finished", details);
        result
    }

    async fn execute_inner(
        &self,
        material: launch_material::Model,
    ) -> Result<session::Model, TerminalLaunchError> {
        let claim = match self
            .runs
            .effects()
            .claim(&material.effect_id, &self.lease_owner, LEASE_SECONDS)
            .await
        {
            Ok(claim) => claim,
            Err(error)
                if error.code() == ticketry_runs::RunsPersistenceErrorCode::LaunchConflict =>
            {
                let effect = launch_effect::Entity::find_by_id(&material.effect_id)
                    .one(&self.database)
                    .await
                    .map_err(super::service::storage)?;
                if effect
                    .is_some_and(|effect| matches!(effect.state.as_str(), "leased" | "applied"))
                {
                    return Err(TerminalLaunchError::new(
                        TerminalLaunchErrorCode::EffectBusy,
                        error.to_string(),
                    ));
                }
                return Err(error.into());
            }
            Err(error) => return Err(error.into()),
        };
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::EffectClaimed)
            .await?;

        let observed = self.runtime.observe(&claim.agent_run_id).await;
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::PreEffectObserved)
            .await?;
        match observed {
            TerminalRuntimeObservation::Running(runtime) => {
                self.settle(&claim, material, runtime).await
            }
            TerminalRuntimeObservation::Missing => self.create_missing(&claim, material).await,
            TerminalRuntimeObservation::Foreign | TerminalRuntimeObservation::Ambiguous => {
                if claim.attempt_count > 1 {
                    self.cleanup_pending(
                        &claim,
                        TerminalLaunchErrorCode::RuntimeConflict,
                        "A prior launch attempt left an unverified runtime identity.",
                    )
                    .await
                } else {
                    self.conflict(
                        &claim,
                        "A runtime holds the intended identity for different work.",
                    )
                    .await
                }
            }
            TerminalRuntimeObservation::Exited { .. } => {
                self.cleanup_pending(
                    &claim,
                    TerminalLaunchErrorCode::RuntimeExited,
                    "The intended terminal runtime exited before settlement.",
                )
                .await
            }
            TerminalRuntimeObservation::Unavailable => {
                self.defer(
                    &claim,
                    TerminalLaunchErrorCode::RuntimeUnavailable,
                    "The terminal runtime could not be inspected.",
                )
                .await
            }
        }
    }

    /// Run a bounded recovery pass over terminal-owned launch effects. Other
    /// Runs effects and cleanup-pending launches stay with their owning worker.
    pub async fn reconcile(&self) -> Result<TerminalLaunchRecoveryReport, TerminalLaunchError> {
        // Chat-host effects and runs belong to the chat host's own recovery.
        let due = self
            .runs
            .effects()
            .due_for_host(RunHostKind::Terminal, RECOVERY_BATCH)
            .await?;
        let mut report = TerminalLaunchRecoveryReport::default();
        for effect in due {
            let Some(material) = launch_material::Entity::find_by_id(&effect.effect_id)
                .one(&self.database)
                .await
                .map_err(super::service::storage)?
            else {
                continue;
            };
            if material.host != RunHostKind::TERMINAL {
                continue;
            }
            if effect.state == "cleanup_pending" {
                report.cleanup_pending += 1;
                continue;
            }
            // Its delivery is still ending the item's live runs, or left it
            // leased and died: replay owns it while the decision is undelivered.
            if super::undelivered_policy::awaits_policy_delivery(&self.database, &effect.request_id)
                .await
                .map_err(super::service::storage)?
            {
                report.deferred += 1;
                continue;
            }
            match self.execute(material).await {
                Ok(_) => report.applied += 1,
                Err(error)
                    if matches!(
                        error.code,
                        TerminalLaunchErrorCode::RuntimeUnavailable
                            | TerminalLaunchErrorCode::EffectBusy
                            | TerminalLaunchErrorCode::InjectedStop
                    ) =>
                {
                    report.deferred += 1;
                }
                Err(_) => report.settled_failures += 1,
            }
        }
        Ok(report)
    }

    async fn create_missing(
        &self,
        claim: &ClaimedLaunch,
        material: launch_material::Model,
    ) -> Result<session::Model, TerminalLaunchError> {
        let refusal =
            ticketry_runs::board_launch_start_refusal(&self.database, &material.request_id)
                .await
                .unwrap_or(Some(BoardLaunchStartRefusal::Retryable(
                    "remote_launch_storage_failed",
                )));
        match refusal {
            None => {}
            Some(BoardLaunchStartRefusal::Retryable(code)) => {
                return self
                    .defer(claim, TerminalLaunchErrorCode::RuntimeUnavailable, code)
                    .await;
            }
            Some(BoardLaunchStartRefusal::Permanent(code)) => {
                let message = "The Board no longer authorizes this provider start.";
                self.runs
                    .effects()
                    .record_outcome(
                        &claim.effect_id,
                        &claim.lease_owner,
                        LaunchOutcome::Failed {
                            code: code.to_owned(),
                            message: message.to_owned(),
                            retryable: false,
                            cleanup_confirmed: true,
                        },
                    )
                    .await?;
                return Err(TerminalLaunchError::new(
                    TerminalLaunchErrorCode::RuntimeStartFailed,
                    message,
                ));
            }
        }
        let creation = self
            .runtime
            .materialize_and_create(&material, &self.checkpoints)
            .await;
        if creation
            .as_ref()
            .is_err_and(|error| error.code == TerminalLaunchErrorCode::InjectedStop)
        {
            return Err(creation.unwrap_err());
        }
        let observed = self.runtime.observe(&claim.agent_run_id).await;
        if let Err(error) = &creation {
            if error.code == TerminalLaunchErrorCode::PromptDeliveryFailed {
                return match observed {
                    TerminalRuntimeObservation::Missing => {
                        self.failed_retryable(claim, error.code, &error.to_string())
                            .await
                    }
                    _ => {
                        self.cleanup_pending(claim, error.code, &error.to_string())
                            .await
                    }
                };
            }
        }
        match observed {
            TerminalRuntimeObservation::Running(runtime) => {
                self.settle(claim, material, runtime).await
            }
            TerminalRuntimeObservation::Missing => match creation {
                Err(error)
                    if matches!(
                        error.code,
                        TerminalLaunchErrorCode::InvalidRequest
                            | TerminalLaunchErrorCode::Conflict
                            | TerminalLaunchErrorCode::RuntimeStartFailed
                            | TerminalLaunchErrorCode::RuntimeExited
                    ) =>
                {
                    self.failed(claim, error.code, &error.to_string()).await
                }
                _ => {
                    self.defer(
                        claim,
                        TerminalLaunchErrorCode::RuntimeUnavailable,
                        "The terminal runtime is provably absent and the launch may retry.",
                    )
                    .await
                }
            },
            TerminalRuntimeObservation::Foreign | TerminalRuntimeObservation::Ambiguous => {
                self.cleanup_pending(
                    claim,
                    TerminalLaunchErrorCode::RuntimeConflict,
                    "Creation left an unverified runtime identity; cleanup needs verified ownership.",
                )
                .await
            }
            TerminalRuntimeObservation::Exited { .. } => {
                self.cleanup_pending(
                    claim,
                    TerminalLaunchErrorCode::RuntimeExited,
                    "Creation left an exited runtime that requires verified cleanup.",
                )
                .await
            }
            TerminalRuntimeObservation::Unavailable => {
                self.cleanup_pending(
                    claim,
                    TerminalLaunchErrorCode::RuntimeUnavailable,
                    "Creation could not prove whether a runtime requires cleanup.",
                )
                .await
            }
        }
    }

    async fn settle(
        &self,
        claim: &ClaimedLaunch,
        material: launch_material::Model,
        runtime: VerifiedTerminalRuntime,
    ) -> Result<session::Model, TerminalLaunchError> {
        let run_id = material.agent_run_id.clone();
        let evidence = json!({
            "agentRunId": run_id,
            "runtimeNamespace": runtime.runtime_namespace,
            "verified": true,
        });
        let settlement = SessionSettlement {
            material,
            runtime,
            lifecycle: self.runs.lifecycle().clone(),
            checkpoints: self.checkpoints.clone(),
        };
        self.runs
            .effects()
            .record_outcome_with(
                &claim.effect_id,
                &claim.lease_owner,
                LaunchOutcome::Applied {
                    runtime_evidence: evidence,
                },
                &settlement,
            )
            .await?;
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::EffectAndStatusSettled)
            .await?;
        self.respond(&run_id).await
    }

    async fn defer<T>(
        &self,
        claim: &ClaimedLaunch,
        code: TerminalLaunchErrorCode,
        message: &str,
    ) -> Result<T, TerminalLaunchError> {
        let public = TerminalLaunchError::new(code, message);
        self.runs
            .effects()
            .defer_claim(
                &claim.effect_id,
                &claim.lease_owner,
                public.code_str(),
                message,
                json!({ "inspection": "deferred", "absenceProven": false }),
            )
            .await?;
        Err(public)
    }

    async fn conflict<T>(
        &self,
        claim: &ClaimedLaunch,
        message: &str,
    ) -> Result<T, TerminalLaunchError> {
        self.runs
            .effects()
            .record_outcome(
                &claim.effect_id,
                &claim.lease_owner,
                LaunchOutcome::Conflicted {
                    code: "terminal_runtime_identity_conflict".to_owned(),
                    message: message.to_owned(),
                    runtime_evidence: json!({ "verified": false, "overwritten": false }),
                },
            )
            .await?;
        Err(TerminalLaunchError::new(
            TerminalLaunchErrorCode::RuntimeConflict,
            message,
        ))
    }

    async fn cleanup_pending<T>(
        &self,
        claim: &ClaimedLaunch,
        code: TerminalLaunchErrorCode,
        message: &str,
    ) -> Result<T, TerminalLaunchError> {
        let public = TerminalLaunchError::new(code, message);
        self.runs
            .effects()
            .record_outcome(
                &claim.effect_id,
                &claim.lease_owner,
                LaunchOutcome::Failed {
                    code: public.code_str().to_owned(),
                    message: message.to_owned(),
                    retryable: false,
                    cleanup_confirmed: false,
                },
            )
            .await?;
        Err(public)
    }

    async fn failed<T>(
        &self,
        claim: &ClaimedLaunch,
        code: TerminalLaunchErrorCode,
        message: &str,
    ) -> Result<T, TerminalLaunchError> {
        let public = TerminalLaunchError::new(code, message);
        self.runs
            .effects()
            .record_outcome(
                &claim.effect_id,
                &claim.lease_owner,
                LaunchOutcome::Failed {
                    code: public.code_str().to_owned(),
                    message: message.to_owned(),
                    retryable: false,
                    cleanup_confirmed: true,
                },
            )
            .await?;
        Err(public)
    }

    async fn failed_retryable<T>(
        &self,
        claim: &ClaimedLaunch,
        code: TerminalLaunchErrorCode,
        message: &str,
    ) -> Result<T, TerminalLaunchError> {
        let public = TerminalLaunchError::new(code, message);
        let effect = launch_effect::Entity::find_by_id(&claim.effect_id)
            .one(&self.database)
            .await
            .map_err(super::service::storage)?;
        let retryable = if let Some(attempt_id) = effect
            .as_ref()
            .and_then(|effect| effect.automation_attempt_id.as_deref())
        {
            automation_attempt::Entity::find_by_id(attempt_id)
                .one(&self.database)
                .await
                .map_err(super::service::storage)?
                .is_some_and(|attempt| delivery_failure_retryable(attempt.retry_of_id.as_deref()))
        } else {
            true
        };
        self.runs
            .effects()
            .record_outcome(
                &claim.effect_id,
                &claim.lease_owner,
                LaunchOutcome::Failed {
                    code: public.code_str().to_owned(),
                    message: message.to_owned(),
                    retryable,
                    cleanup_confirmed: true,
                },
            )
            .await?;
        Err(public)
    }
}

fn delivery_failure_retryable(retry_of_id: Option<&str>) -> bool {
    retry_of_id.is_none()
}

#[cfg(test)]
mod prompt_delivery_failure_tests {
    use super::delivery_failure_retryable;

    #[test]
    fn prompt_delivery_failure_allows_only_one_user_retry() {
        assert!(delivery_failure_retryable(None));
        assert!(!delivery_failure_retryable(Some("root-attempt")));
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TerminalLaunchRecoveryReport {
    pub applied: usize,
    pub deferred: usize,
    pub cleanup_pending: usize,
    pub settled_failures: usize,
}

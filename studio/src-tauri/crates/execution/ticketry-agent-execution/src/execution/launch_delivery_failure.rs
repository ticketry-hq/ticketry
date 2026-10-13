//! Preserve the terminal owner's reason before projecting its stable code.
use ticketry_launch::TerminalLaunchError;
use ticketry_work_management::LaunchPolicyDecision;

pub(super) struct DeliveryFailure {
    code: String,
    detail: String,
}

impl From<TerminalLaunchError> for DeliveryFailure {
    fn from(error: TerminalLaunchError) -> Self {
        Self {
            code: error.code_str().to_owned(),
            detail: error.to_string(),
        }
    }
}

impl From<String> for DeliveryFailure {
    fn from(error: String) -> Self {
        Self {
            code: error.clone(),
            detail: error,
        }
    }
}

pub(super) fn log_failure(decision: &LaunchPolicyDecision, error: DeliveryFailure) -> String {
    eprintln!(
        "Ticketry could not execute Rust launch policy decision {}: {}: {}",
        decision.decision_id, error.code, error.detail,
    );
    let _ = ticketry_diagnostics::process_file_log().record(
        "launch",
        "error",
        "launch-policy-delivery-failed",
        serde_json::json!({
            "decisionId": decision.decision_id,
            "code": error.code,
            "detail": error.detail,
        }),
    );
    error.code
}

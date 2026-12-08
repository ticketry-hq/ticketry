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

#[cfg(test)]
mod tests {
    use ticketry_launch::TerminalLaunchErrorCode;

    use super::*;

    #[test]
    fn chat_codes_and_an_unconfirmed_previous_run_reach_the_log_by_name() {
        for (code, name) in [
            (
                TerminalLaunchErrorCode::ChatHostUnavailable,
                "chat_host_unavailable",
            ),
            (
                TerminalLaunchErrorCode::ChatProviderUnsupported,
                "chat_provider_unsupported",
            ),
            (
                TerminalLaunchErrorCode::ChatProfileUnsupported,
                "chat_profile_unsupported",
            ),
            (
                TerminalLaunchErrorCode::PreviousRunUnconfirmed,
                "previous_run_unconfirmed",
            ),
        ] {
            let failure = DeliveryFailure::from(TerminalLaunchError::new(code, "refused"));
            assert_eq!(failure.code, name);
        }
        // Replacement reports its settled code as text.
        let failure = DeliveryFailure::from("previous_run_unconfirmed".to_owned());
        assert_eq!(failure.code, "previous_run_unconfirmed");
    }
}

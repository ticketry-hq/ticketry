use ticketry_runs::RunsPersistenceError;

use crate::run_host::RunHostError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalLaunchErrorCode {
    InvalidRequest,
    TicketClosed,
    UnusableFolder,
    Conflict,
    EffectBusy,
    RuntimeUnavailable,
    RuntimeStartFailed,
    RuntimeConflict,
    RuntimeExited,
    PromptDeliveryFailed,
    ResumeUnknown,
    ResumeActive,
    ResumeSessionless,
    ResumeAgentless,
    ResumeUnsupported,
    ResumeWrongScope,
    ResumeAlreadyResumed,
    Storage,
    InjectedStop,
    /// The chat host is not running or cannot take a ticket launch now.
    ChatHostUnavailable,
    /// The chat host cannot run the launch's provider.
    ChatProviderUnsupported,
    /// A profile governs the launch; the chat host cannot honour one.
    ChatProfileUnsupported,
    /// A previous run's end is not confirmed yet (live, ending, or unknown).
    PreviousRunUnconfirmed,
    /// A chat ticket's folder is not a Git checkout on a branch (D-33).
    ChatFolderNotACheckout,
    /// The chat host refused to start the ticket's thread.
    ChatLaunchRejected,
}

#[derive(Debug)]
pub struct TerminalLaunchError {
    pub code: TerminalLaunchErrorCode,
    message: String,
}

impl TerminalLaunchError {
    pub fn new(code: TerminalLaunchErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    #[doc(hidden)]
    pub fn unusable_folder(message: impl Into<String>) -> Self {
        Self::new(TerminalLaunchErrorCode::UnusableFolder, message)
    }

    #[doc(hidden)]
    pub fn runtime_start_failed(message: impl Into<String>) -> Self {
        Self::new(TerminalLaunchErrorCode::RuntimeStartFailed, message)
    }

    pub fn code_str(&self) -> &'static str {
        match self.code {
            TerminalLaunchErrorCode::InvalidRequest => "terminal_launch_invalid",
            TerminalLaunchErrorCode::TicketClosed => "ticket_closed",
            TerminalLaunchErrorCode::UnusableFolder => "module_folder_unusable",
            TerminalLaunchErrorCode::Conflict => "terminal_launch_conflict",
            TerminalLaunchErrorCode::EffectBusy => "terminal_launch_busy",
            TerminalLaunchErrorCode::RuntimeUnavailable => "terminal_runtime_unavailable",
            TerminalLaunchErrorCode::RuntimeStartFailed => "terminal_runtime_start_failed",
            TerminalLaunchErrorCode::RuntimeConflict => "terminal_runtime_identity_conflict",
            TerminalLaunchErrorCode::RuntimeExited => "terminal_runtime_exited",
            TerminalLaunchErrorCode::PromptDeliveryFailed => "prompt_delivery_failed",
            TerminalLaunchErrorCode::ResumeUnknown => "resume_unknown",
            TerminalLaunchErrorCode::ResumeActive => "resume_active",
            TerminalLaunchErrorCode::ResumeSessionless => "resume_sessionless",
            TerminalLaunchErrorCode::ResumeAgentless => "resume_agentless",
            TerminalLaunchErrorCode::ResumeUnsupported => "resume_unsupported",
            TerminalLaunchErrorCode::ResumeWrongScope => "resume_wrong_scope",
            TerminalLaunchErrorCode::ResumeAlreadyResumed => "resume_already_resumed",
            TerminalLaunchErrorCode::Storage => "terminal_launch_storage_failed",
            TerminalLaunchErrorCode::InjectedStop => "terminal_launch_injected_stop",
            TerminalLaunchErrorCode::ChatHostUnavailable => "chat_host_unavailable",
            TerminalLaunchErrorCode::ChatProviderUnsupported => "chat_provider_unsupported",
            TerminalLaunchErrorCode::ChatProfileUnsupported => "chat_profile_unsupported",
            TerminalLaunchErrorCode::PreviousRunUnconfirmed => "previous_run_unconfirmed",
            TerminalLaunchErrorCode::ChatFolderNotACheckout => "chat_folder_not_a_checkout",
            TerminalLaunchErrorCode::ChatLaunchRejected => "chat_launch_rejected",
        }
    }
}

impl From<RunsPersistenceError> for TerminalLaunchError {
    fn from(error: RunsPersistenceError) -> Self {
        use ticketry_runs::RunsPersistenceErrorCode;
        let code = match error.code() {
            RunsPersistenceErrorCode::LaunchConflict => TerminalLaunchErrorCode::Conflict,
            RunsPersistenceErrorCode::LaunchLeaseNotHeld => TerminalLaunchErrorCode::EffectBusy,
            RunsPersistenceErrorCode::Storage => TerminalLaunchErrorCode::Storage,
            RunsPersistenceErrorCode::ChatHostUnavailable => {
                TerminalLaunchErrorCode::ChatHostUnavailable
            }
            RunsPersistenceErrorCode::PreviousRunUnconfirmed => {
                TerminalLaunchErrorCode::PreviousRunUnconfirmed
            }
            _ => TerminalLaunchErrorCode::InvalidRequest,
        };
        Self::new(code, error.to_string())
    }
}

impl From<RunHostError> for TerminalLaunchError {
    fn from(error: RunHostError) -> Self {
        let code = match &error {
            RunHostError::Unavailable => TerminalLaunchErrorCode::ChatHostUnavailable,
            RunHostError::Storage { .. } => TerminalLaunchErrorCode::Storage,
            RunHostError::Rejected { .. } => TerminalLaunchErrorCode::ChatLaunchRejected,
            RunHostError::Unsupported | RunHostError::Pending { .. } => {
                TerminalLaunchErrorCode::RuntimeStartFailed
            }
        };
        Self::new(code, error.to_string())
    }
}

impl std::fmt::Display for TerminalLaunchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TerminalLaunchError {}

#[cfg(test)]
mod tests {
    use ticketry_runs::RunsPersistenceErrorCode;

    use super::*;

    #[test]
    fn chat_refusals_keep_their_codes() {
        let outage = TerminalLaunchError::from(RunsPersistenceError::new(
            RunsPersistenceErrorCode::ChatHostUnavailable,
            "down",
        ));
        assert_eq!(outage.code, TerminalLaunchErrorCode::ChatHostUnavailable);
        assert_eq!(outage.code_str(), "chat_host_unavailable");
        let host = TerminalLaunchError::from(RunHostError::Unavailable);
        assert_eq!(host.code_str(), "chat_host_unavailable");
        let rejected = TerminalLaunchError::from(RunHostError::Rejected {
            message: "no".to_owned(),
        });
        assert_eq!(rejected.code_str(), "chat_launch_rejected");
        for (code, name) in [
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
            (
                TerminalLaunchErrorCode::ChatFolderNotACheckout,
                "chat_folder_not_a_checkout",
            ),
        ] {
            assert_eq!(TerminalLaunchError::new(code, "no").code_str(), name);
        }
    }

    #[test]
    fn an_unconfirmed_previous_run_keeps_its_code_through_the_launch_error() {
        let error = TerminalLaunchError::from(RunsPersistenceError::new(
            RunsPersistenceErrorCode::PreviousRunUnconfirmed,
            "ending",
        ));
        assert_eq!(error.code, TerminalLaunchErrorCode::PreviousRunUnconfirmed);
        assert_eq!(error.code_str(), "previous_run_unconfirmed");
        assert_ne!(error.code, TerminalLaunchErrorCode::InvalidRequest);
    }
}

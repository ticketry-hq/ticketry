use sea_orm::DbErr;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RunsPersistenceErrorCode {
    AdoptionUnavailable,
    IncompatibleSchema,
    InvalidHistory,
    InvalidLaunchIntent,
    InvalidAttempt,
    AttemptNotFound,
    AttemptNotFailed,
    AttemptNotRetryable,
    InvalidTimestamp,
    InvalidLifecycleFact,
    InvalidProviderSession,
    NotFound,
    Unauthorized,
    Conflict,
    LaunchConflict,
    LaunchEffectNotFound,
    LaunchLeaseNotHeld,
    /// The chat host refused: it is not Ready or cannot take ticket launches.
    ChatHostUnavailable,
    /// A previous run's end is not confirmed yet: its host reports it live,
    /// ending, or cannot say.
    PreviousRunUnconfirmed,
    Storage,
}

#[derive(Debug)]
pub struct RunsPersistenceError {
    code: RunsPersistenceErrorCode,
    message: String,
    source: Option<DbErr>,
}

impl RunsPersistenceError {
    pub fn new(code: RunsPersistenceErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            source: None,
        }
    }

    pub fn storage(context: &'static str, source: DbErr) -> Self {
        // Public errors stay concise; retain the database cause for diagnosis.
        let _ = ticketry_diagnostics::process_file_log().record(
            "runs",
            "error",
            "storage-failed",
            serde_json::json!({ "context": context, "cause": source.to_string() }),
        );
        Self {
            code: RunsPersistenceErrorCode::Storage,
            message: context.to_owned(),
            source: Some(source),
        }
    }

    pub fn code(&self) -> RunsPersistenceErrorCode {
        self.code
    }

    pub fn code_str(&self) -> &'static str {
        match self.code {
            RunsPersistenceErrorCode::AdoptionUnavailable => "runs_adoption_unavailable",
            RunsPersistenceErrorCode::IncompatibleSchema => "runs_schema_incompatible",
            RunsPersistenceErrorCode::InvalidHistory => "runs_history_invalid",
            RunsPersistenceErrorCode::InvalidLaunchIntent => "launch_intent_invalid",
            RunsPersistenceErrorCode::InvalidAttempt => "automation_attempt_invalid",
            RunsPersistenceErrorCode::AttemptNotFound => "automation_attempt_not_found",
            RunsPersistenceErrorCode::AttemptNotFailed => "automation_attempt_not_failed",
            RunsPersistenceErrorCode::AttemptNotRetryable => "automation_attempt_not_retryable",
            RunsPersistenceErrorCode::InvalidTimestamp => "timestamp_invalid",
            RunsPersistenceErrorCode::InvalidLifecycleFact => "lifecycle_fact_invalid",
            RunsPersistenceErrorCode::InvalidProviderSession => "provider_session_invalid",
            RunsPersistenceErrorCode::NotFound => "agent_run_not_found",
            RunsPersistenceErrorCode::Unauthorized => "caller_run_unbound",
            RunsPersistenceErrorCode::Conflict => "runs_conflict",
            RunsPersistenceErrorCode::LaunchConflict => "launch_conflict",
            RunsPersistenceErrorCode::LaunchEffectNotFound => "launch_effect_not_found",
            RunsPersistenceErrorCode::LaunchLeaseNotHeld => "launch_lease_not_held",
            RunsPersistenceErrorCode::ChatHostUnavailable => "chat_host_unavailable",
            RunsPersistenceErrorCode::PreviousRunUnconfirmed => "previous_run_unconfirmed",
            RunsPersistenceErrorCode::Storage => "runs_storage_failed",
        }
    }
}

impl std::fmt::Display for RunsPersistenceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for RunsPersistenceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

impl From<DbErr> for RunsPersistenceError {
    fn from(source: DbErr) -> Self {
        Self::storage("Runs storage operation failed", source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_host_refusal_has_its_own_code() {
        let error = RunsPersistenceError::new(
            RunsPersistenceErrorCode::ChatHostUnavailable,
            "The chat host is not running.",
        );
        assert_eq!(error.code(), RunsPersistenceErrorCode::ChatHostUnavailable);
        assert_eq!(error.code_str(), "chat_host_unavailable");
    }

    #[test]
    fn an_unconfirmed_previous_run_has_its_own_code() {
        let error = RunsPersistenceError::new(
            RunsPersistenceErrorCode::PreviousRunUnconfirmed,
            "The previous run's end is not confirmed.",
        );
        assert_eq!(
            error.code(),
            RunsPersistenceErrorCode::PreviousRunUnconfirmed
        );
        assert_eq!(error.code_str(), "previous_run_unconfirmed");
    }
}

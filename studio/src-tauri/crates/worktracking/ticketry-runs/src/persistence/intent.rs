use std::collections::BTreeSet;

use serde_json::Value;

use super::{RunHostKind, RunsPersistenceError, RunsPersistenceErrorCode};

const ALLOWED_FIELDS: [&str; 13] = [
    "chatEnvironmentId",
    "effectId",
    "agentRunId",
    "automationAttemptId",
    "requestId",
    "projectId",
    "issueId",
    "scope",
    "provider",
    "targetKind",
    "targetId",
    "policyReference",
    "host",
];

/// Immutable, normalized launch data. It deliberately has no command,
/// executable, environment, prompt, credential, or token field.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchIntent {
    pub chat_environment_id: Option<String>,
    pub effect_id: String,
    pub agent_run_id: String,
    pub automation_attempt_id: Option<String>,
    pub request_id: String,
    pub project_id: String,
    pub issue_id: String,
    pub scope: String,
    pub provider: Option<String>,
    pub target_kind: String,
    pub target_id: String,
    pub policy_reference: Option<String>,
    /// Where the run lives. It is part of the immutable intent: a resent
    /// request naming another host is a conflict, not a reuse.
    pub host: RunHostKind,
}

impl LaunchIntent {
    pub fn from_json(value: &Value) -> Result<Self, RunsPersistenceError> {
        let object = value
            .as_object()
            .ok_or_else(|| invalid("launch intent must be an object"))?;
        let allowed = ALLOWED_FIELDS.into_iter().collect::<BTreeSet<_>>();
        if let Some(field) = object
            .keys()
            .find(|field| !allowed.contains(field.as_str()))
        {
            return Err(invalid(format!(
                "launch intent contains forbidden or unsupported field '{field}'"
            )));
        }
        let intent = Self {
            chat_environment_id: optional(object, "chatEnvironmentId")?,
            effect_id: required(object, "effectId")?,
            agent_run_id: required(object, "agentRunId")?,
            automation_attempt_id: optional(object, "automationAttemptId")?,
            request_id: required(object, "requestId")?,
            project_id: required(object, "projectId")?,
            issue_id: required(object, "issueId")?,
            scope: required(object, "scope")?,
            provider: optional(object, "provider")?,
            target_kind: required(object, "targetKind")?,
            target_id: required(object, "targetId")?,
            policy_reference: optional(object, "policyReference")?,
            host: host(object)?,
        };
        intent.validate()?;
        Ok(intent)
    }

    pub fn validate(&self) -> Result<(), RunsPersistenceError> {
        for (name, value) in [
            ("effectId", self.effect_id.as_str()),
            ("agentRunId", self.agent_run_id.as_str()),
            ("requestId", self.request_id.as_str()),
            ("projectId", self.project_id.as_str()),
            ("issueId", self.issue_id.as_str()),
            ("scope", self.scope.as_str()),
            ("targetKind", self.target_kind.as_str()),
            ("targetId", self.target_id.as_str()),
        ] {
            if value.trim().is_empty() || value.len() > 255 || value.chars().any(char::is_control) {
                return Err(invalid(format!("launch intent field '{name}' is invalid")));
            }
        }
        for (name, value) in [
            ("chatEnvironmentId", self.chat_environment_id.as_deref()),
            ("automationAttemptId", self.automation_attempt_id.as_deref()),
            ("provider", self.provider.as_deref()),
            ("policyReference", self.policy_reference.as_deref()),
        ] {
            if value.is_some_and(|value| {
                value.trim().is_empty() || value.len() > 255 || value.chars().any(char::is_control)
            }) {
                return Err(invalid(format!("launch intent field '{name}' is invalid")));
            }
        }
        if self.chat_environment_id.is_some() && self.host != RunHostKind::T3Thread {
            return Err(invalid("a chat environment requires the chat host"));
        }
        if self.scope == "shell" {
            if self.provider.is_some()
                || self.automation_attempt_id.is_some()
                || self.policy_reference.is_some()
            {
                return Err(invalid(
                    "shell launch intent cannot carry provider or workflow metadata",
                ));
            }
        } else if self.provider.is_none() {
            return Err(invalid("agent launch intent requires a provider"));
        }
        Ok(())
    }
}

fn required(
    object: &serde_json::Map<String, Value>,
    field: &'static str,
) -> Result<String, RunsPersistenceError> {
    object
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| invalid(format!("launch intent requires string field '{field}'")))
}

fn optional(
    object: &serde_json::Map<String, Value>,
    field: &'static str,
) -> Result<Option<String>, RunsPersistenceError> {
    match object.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid(format!(
            "launch intent field '{field}' must be a string or null"
        ))),
    }
}

/// An intent written before the chat host existed has no host: it is a
/// terminal launch.
fn host(object: &serde_json::Map<String, Value>) -> Result<RunHostKind, RunsPersistenceError> {
    match optional(object, "host")? {
        None => Ok(RunHostKind::Terminal),
        Some(value) => RunHostKind::parse(&value)
            .ok_or_else(|| invalid("launch intent field 'host' is invalid")),
    }
}

fn invalid(message: impl Into<String>) -> RunsPersistenceError {
    RunsPersistenceError::new(RunsPersistenceErrorCode::InvalidLaunchIntent, message)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{LaunchIntent, RunHostKind};

    fn intent_json() -> serde_json::Value {
        json!({
            "effectId": "effect-1", "agentRunId": "run-1", "requestId": "request-1",
            "projectId": "project-1", "issueId": "issue-1", "scope": "task",
            "provider": "codex", "targetKind": "terminal", "targetId": "run-1"
        })
    }

    #[test]
    fn launch_intent_without_host_is_a_terminal_launch() {
        let intent = LaunchIntent::from_json(&intent_json()).unwrap();
        assert_eq!(intent.host, RunHostKind::Terminal);
    }

    #[test]
    fn launch_intent_carries_a_t3_thread_host() {
        let mut value = intent_json();
        value["host"] = json!("t3_thread");
        assert_eq!(
            LaunchIntent::from_json(&value).unwrap().host,
            RunHostKind::T3Thread
        );
        value["host"] = json!("tmux");
        assert!(LaunchIntent::from_json(&value).is_err());
    }

    #[test]
    fn an_explicit_chat_environment_is_part_of_the_intent_and_requires_chat() {
        let mut value = intent_json();
        value["chatEnvironmentId"] = json!("attached-environment");
        assert!(LaunchIntent::from_json(&value).is_err());
        value["host"] = json!("t3_thread");
        let first = LaunchIntent::from_json(&value).unwrap();
        assert_eq!(first.chat_environment_id.as_deref(), Some("attached-environment"));
        value["chatEnvironmentId"] = json!("other-environment");
        assert_ne!(first, LaunchIntent::from_json(&value).unwrap());
        value["chatEnvironmentId"] = json!("");
        assert!(LaunchIntent::from_json(&value).is_err());
    }
}

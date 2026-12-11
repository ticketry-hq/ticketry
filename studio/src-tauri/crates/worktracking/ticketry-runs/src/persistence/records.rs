#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentRunRecord {
    pub id: String,
    pub issue_id: String,
    pub ticket_seq: Option<i32>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub reasoning: Option<String>,
    pub status: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub cwd: Option<String>,
    pub provider_session_id: Option<String>,
    pub lifecycle_state: Option<String>,
    pub lifecycle_updated_at: Option<String>,
    pub design_dir: Option<String>,
    pub resumed_from: Option<String>,
    pub scope: String,
    pub launch_state: Option<String>,
    pub launch_model: Option<String>,
    pub attention_reason: Option<String>,
    pub stage_skill_availability: Option<String>,
    pub host: String,
}

/// Scope-safe public projection. Initial prompts, raw run errors, and command
/// material stay private; advisory skill observations include searched roots
/// and read failures so the person can diagnose unavailable skills.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, CustomOutputType)]
pub struct AgentRunHolding {
    pub agent_run_id: String,
    pub project_id: String,
    pub task_id: Option<String>,
    pub module_id: String,
    pub agent: Option<String>,
    pub scope: String,
    pub workflow_chat: bool,
    pub launch_state: Option<String>,
    pub launch_model: Option<String>,
    pub started_at: String,
    pub state: String,
    pub effective_state: String,
    pub updated_at: String,
    pub provider_session_id: Option<String>,
    pub output_sequence: i64,
    pub last_output_at: Option<String>,
    pub attention_reason: Option<String>,
    pub stage_skill_availability: Option<String>,
    /// Where the run lives: `terminal` or `t3_thread`.
    pub host: String,
    /// When the chat host last saw activity Ticketry did not start. The
    /// thread identity itself is not part of the holding.
    pub outside_activity_at: Option<String>,
    /// When a person closed this chat-hosted run. A closed run gets no
    /// ticket Chat tab; outside activity clears it.
    pub closed_at: Option<String>,
    pub board_location: Option<BoardRunLocation>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, CustomOutputType)]
pub struct BoardRunLocation {
    pub mac_id: String,
    pub mac_name: String,
    pub person_id: Option<String>,
    pub person_name: Option<String>,
    pub source_run_id: String,
    pub remote: bool,
    pub last_known: bool,
    pub t3_environment_id: Option<String>,
    pub t3_thread_id: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AutomationAttemptRecord {
    pub id: String,
    pub transition_id: String,
    pub issue_id: String,
    pub from_state_id: String,
    pub to_state_id: String,
    pub workflow_revision: i32,
    pub status: String,
    pub agent: Option<String>,
    pub agent_run_id: Option<String>,
    pub delivery_mode: Option<String>,
    pub error: Option<String>,
    pub error_details: Option<String>,
    pub retryable: bool,
    pub dismissed_at: Option<String>,
    pub retry_of_id: Option<String>,
    pub root_attempt_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Public, lineage-shaped attempt record consumed by Studio and supported
/// callers. Database UUIDs are formatted at this boundary and typed failure
/// details remain JSON rather than being flattened into transient strings.
#[derive(Clone, Debug, PartialEq, Serialize, CustomOutputType)]
pub struct AutomationAttemptProjection {
    pub attempt_id: String,
    pub root_attempt_id: String,
    pub retry_of_attempt_id: Option<String>,
    pub work_item_id: String,
    pub status: String,
    pub error: Option<String>,
    pub failure: Option<AttemptFailure>,
    pub retryable: bool,
    pub agent_run_id: Option<String>,
    pub delivery_mode: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AttemptFailure(pub serde_json::Value);

impl CustomOutputType for AttemptFailure {
    fn gql_output_type_ref(_ctx: &'static BuilderContext) -> TypeRef {
        TypeRef::named_nn("Json")
    }

    fn gql_field_value(self, _ctx: &'static BuilderContext) -> Option<FieldValue<'static>> {
        seaography::async_graphql::Value::from_json(self.0)
            .ok()
            .map(FieldValue::value)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransitionOccurrence {
    pub occurrence_id: String,
    pub issue_id: String,
    pub project_id: String,
    pub from_state_id: String,
    pub to_state_id: String,
    pub workflow_revision: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AttemptOutcome {
    Skipped {
        reason: String,
        details: serde_json::Value,
    },
    Succeeded {
        agent: String,
        agent_run_id: String,
    },
    Failed {
        error: String,
        failure: serde_json::Value,
        retryable: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatusEventRecord {
    pub cursor: i64,
    pub event_id: String,
    pub project_id: String,
    pub event_kind: String,
    pub payload_version: i32,
    pub subject_kind: String,
    pub subject_id: String,
    pub agent_run_id: Option<String>,
    pub automation_attempt_id: Option<String>,
    pub work_item_id: Option<String>,
    pub payload: String,
    pub committed_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchEffectRecord {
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
    pub host: String,
    pub state: String,
    pub lease_owner: Option<String>,
    pub lease_expires_at: Option<String>,
    pub attempt_count: i32,
    pub last_error_code: Option<String>,
    pub last_error_message: Option<String>,
    pub runtime_evidence: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub applied_at: Option<String>,
}
use seaography::{
    async_graphql::dynamic::{FieldValue, TypeRef},
    BuilderContext, CustomOutputType,
};
use serde::Serialize;

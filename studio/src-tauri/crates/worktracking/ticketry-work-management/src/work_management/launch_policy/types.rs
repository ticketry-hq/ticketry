use sea_orm::DbErr;
use serde::{Deserialize, Serialize};

pub const DECISION_VERSION: i32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallerScope {
    Interactive,
    RunNow,
    AutoStart,
    Subtree,
    /// One explicitly requested retry of a failed Automation Attempt. The
    /// attempt itself is the idempotency key, so a retry is performed exactly
    /// once no matter how often the decision is re-read or re-delivered.
    Retry,
}

impl CallerScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::RunNow => "run_now",
            Self::AutoStart => "auto_start",
            Self::Subtree => "subtree",
            Self::Retry => "retry",
        }
    }

    /// Who asked: a person through Run item, Run now, the launch menu or
    /// MCP, or the workflow. The Workflow chat role follows from it.
    pub fn requester(self) -> ticketry_runs::RunRequester {
        match self {
            Self::Interactive | Self::RunNow => ticketry_runs::RunRequester::Person,
            Self::AutoStart | Self::Subtree | Self::Retry => ticketry_runs::RunRequester::Workflow,
        }
    }

    /// A workflow start runs with no person watching it.
    pub fn unattended(self) -> bool {
        self.requester() == ticketry_runs::RunRequester::Workflow
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchPolicyRequest {
    pub chat_environment_id: Option<String>,
    pub task_id: String,
    pub destination_state_id: Option<String>,
    pub provider_override: Option<String>,
    pub caller_scope: CallerScope,
    pub idempotency_key: String,
    /// The transition crossed a handoff edge, so the destination is delivered
    /// into the work item's live agent session when it still has one.
    pub handoff: bool,
    /// A person's per-run host choice (`terminal` or `t3_thread`); None
    /// leaves the host to the default. Stored as a string so the decision
    /// stays provider-neutral.
    pub host: Option<String>,
    /// This run's own model, note and Mac choice.
    pub pick: super::LaunchPick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ModuleLinkInput {
    pub module_id: String,
    pub path: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LaunchPolicyDecision {
    /// Explicit environment selection survives decision replay.
    #[serde(default)]
    pub chat_environment_id: Option<String>,
    pub version: i32,
    pub decision_id: String,
    pub policy_identity: String,
    pub policy_version: i32,
    pub caller_scope: CallerScope,
    pub idempotency_key: String,
    /// Decisions recorded before handoff existed deserialize as fresh launches,
    /// which is what they were.
    #[serde(default)]
    pub handoff: bool,
    /// The person's per-run host choice, so a replayed decision launches on
    /// the same host. Decisions recorded before Phase 3 read None.
    #[serde(default)]
    pub host: Option<String>,
    pub task_id: String,
    pub project_id: String,
    pub issue_type_id: String,
    pub state_id: String,
    #[serde(default)]
    pub state_name: Option<String>,
    #[serde(default)]
    pub pipeline: Option<crate::work_management::stage_pipeline::StagePipelineDefinition>,
    pub prompt: String,
    pub required_skills: Vec<String>,
    #[serde(default)]
    pub stage_skills: Vec<String>,
    pub provider: String,
    #[serde(default)]
    pub profile: Option<String>,
    pub model: Option<String>,
    pub reasoning: Option<String>,
    /// The model was picked by a person, so T3 Code's list decides whether it
    /// can run rather than Ticketry's catalogue.
    #[serde(default)]
    pub picked: bool,
    /// The account the pick names.
    #[serde(default)]
    pub account: Option<ticketry_settings::LaunchAccount>,
    /// What the person added for the agent.
    #[serde(default)]
    pub note: Option<String>,
    /// Another Board Mac this ticket or stage is set to run on.
    #[serde(default)]
    pub run_on_mac: Option<String>,
    pub module_link: ModuleLinkInput,
}

#[derive(Debug)]
pub enum LaunchPolicyError {
    Rejected { code: &'static str, message: String },
    Database(DbErr),
}

impl LaunchPolicyError {
    pub fn rejected(code: &'static str, message: impl Into<String>) -> Self {
        Self::Rejected {
            code,
            message: message.into(),
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Rejected { code, .. } => code,
            Self::Database(_) => "launch_policy_storage_failed",
        }
    }
}

impl std::fmt::Display for LaunchPolicyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected { message, .. } => formatter.write_str(message),
            Self::Database(error) => write!(formatter, "Launch policy storage failed: {error}"),
        }
    }
}

impl std::error::Error for LaunchPolicyError {}

impl From<DbErr> for LaunchPolicyError {
    fn from(error: DbErr) -> Self {
        Self::Database(error)
    }
}

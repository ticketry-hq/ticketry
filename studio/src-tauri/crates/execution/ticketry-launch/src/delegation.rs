//! A ticket Chat parent's delegation of one of its subtasks to a child
//! thread on the chat host (CDN-4087). The MCP surface checks the caller,
//! the target and launch policy; the host checks the parent's thread,
//! reserves the subtask, sends the one T3 operation and binds the child run
//! only once the child thread is verified.

use std::fmt;

/// One delegation as the host receives it. Every identity comes from the
/// authenticated run, never from the caller's arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DelegationRequest {
    /// The calling ticket Chat run.
    pub parent_agent_run_id: String,
    pub parent_issue_id: String,
    pub parent_key: String,
    pub project_id: String,
    /// The subtask; a direct child of the parent's work item.
    pub target_issue_id: String,
    pub target_key: String,
    pub brief: String,
    /// The caller's stable id; a repeat with the same input answers the
    /// same delegation, a repeat with other input is refused.
    pub client_request_id: String,
    /// A model the caller asked for; only the parent thread's own model is
    /// permitted.
    pub model: Option<String>,
    /// The provider launch policy resolved for the subtask.
    pub policy_provider: String,
}

/// How far a delegation got.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DelegationState {
    /// The child thread was verified and its run bound to the subtask.
    Launched,
    /// T3 has the request but the child is not verified yet; asking again
    /// with the same client request id finishes it.
    Pending,
}

impl DelegationState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Launched => "launched",
            Self::Pending => "pending",
        }
    }
}

/// What a delegation produced.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DelegationReport {
    pub state: DelegationState,
    /// The child's Ticketry run, minted when the subtask was reserved.
    pub agent_run_id: String,
    pub command_id: String,
    pub environment_id: String,
    /// T3's delegated-task id, once T3 shows it.
    pub delegated_task_id: Option<String>,
    /// The verified child thread; present only when launched.
    pub child_thread_id: Option<String>,
}

/// Why a delegation was refused. `code` is stable and machine readable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DelegationRefusal {
    pub code: &'static str,
    pub message: String,
}

impl DelegationRefusal {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for DelegationRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for DelegationRefusal {}

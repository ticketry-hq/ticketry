use crate::execution::graph::{ExecutionMode, GraphAccess};
use ticketry_entities::graph_run;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRunRequest {
    pub root_id: String,
    pub access: GraphAccess,
    pub mode: Option<ExecutionMode>,
    pub provider_override: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchedChild {
    pub task_id: String,
    pub agent_run_id: String,
    pub provider: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRunResult {
    pub graph_run: graph_run::Model,
    pub dirty_base_task_ids: Vec<String>,
    pub launched: Vec<LaunchedChild>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRunAdvanceResult {
    pub root_id: String,
    pub launched: Vec<LaunchedChild>,
    pub terminal_reconciliation_requested: bool,
    /// `<code>:<agent run id>` of the chat run holding a serial frontier
    /// because its end is unconfirmed: `chat_host_unavailable` when it is
    /// live with no chat host installed, else `previous_run_unconfirmed`.
    pub frontier_held_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResetGraphRunResult {
    pub root_id: String,
    pub cleared_task_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedGraphRunResult {
    pub graph_run: graph_run::Model,
    pub cleared_task_ids: Vec<String>,
}

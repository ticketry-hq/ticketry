//! Execution capability: dependency graph, run persistence, and reconciliation.

pub(crate) mod chat_delivery;
mod chat_handoff;
pub(crate) mod chat_run_standing;
pub(crate) mod graph;
pub(crate) mod graph_run;
pub(crate) mod handoff;
pub(crate) mod launch_delivery;
mod launch_delivery_failure;
pub(crate) mod launched_run;
pub(crate) mod live_session_prompt_delivery;
pub(crate) mod merge_preparation_launcher;
pub(crate) mod persistence;
pub(crate) mod reconciliation;
mod recorded_launch;
mod remote_launch;
mod remote_workflow;
mod replacement;
mod run_ending;
pub(crate) mod run_item;
pub(crate) mod run_now;
mod stage_skills;

pub use remote_launch::{
    BoardLaunchAccepted, BoardLaunchDestination, BoardLaunchRefusal, BoardLaunchRequest,
    LocalProviderSignIn, REMOTE_LAUNCH_BEHIND,
};

pub use remote_workflow::{
    apply_local_board_workflow_request, receive_board_workflow_request, BoardWorkflowAction,
    BoardWorkflowOutcome, BoardWorkflowRequest,
};

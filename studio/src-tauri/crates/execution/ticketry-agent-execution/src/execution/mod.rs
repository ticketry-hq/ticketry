//! Execution capability: dependency graph, run persistence, and reconciliation.

pub(crate) mod chat_delivery;
mod chat_handoff;
pub(crate) mod chat_run_standing;
mod decision_prompt;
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
mod replacement;
pub(crate) mod run_item;
mod run_item_chat_follow_up;
mod run_ending;
pub(crate) mod run_now;
mod stage_skills;
mod thread_retitle;
mod thread_retitle_sends;

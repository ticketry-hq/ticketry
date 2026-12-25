//! The shared binary for tests that point the process at a disposable tmux.
//!
//! Each of these tests holds `common::isolated_tmux::TMUX_ENV_LOCK` while it
//! changes `TMUX_TMPDIR` and `MUXED_DATA_DIR`, so they run one at a time. The
//! lock only works if every file uses this one `common`: write
//! `use crate::common;`, never `mod common;`.
//!
//! The files stay in `tests/`; `cargo test --test terminal <file>::` runs one.

#[path = "../common/mod.rs"]
mod common;

#[path = "../agent_replacement.rs"]
mod agent_replacement;
#[path = "../agent_run_create_graphql.rs"]
mod agent_run_create_graphql;
#[path = "../chat_conversation_name.rs"]
mod chat_conversation_name;
#[path = "../mcp_graph_run_mode.rs"]
mod mcp_graph_run_mode;
#[path = "../native_terminal_scroll_bridge.rs"]
mod native_terminal_scroll_bridge;
#[path = "../prompt_delivery.rs"]
mod prompt_delivery;
#[path = "../slice6_execution_proof.rs"]
mod slice6_execution_proof;
#[path = "../slice6_execution_recovery.rs"]
mod slice6_execution_recovery;
#[path = "../task_launch_prompt.rs"]
mod task_launch_prompt;
#[path = "../temporary_profile_teardown.rs"]
mod temporary_profile_teardown;
#[path = "../terminal_cleanup.rs"]
mod terminal_cleanup;
#[path = "../terminal_cleanup_action_compatibility.rs"]
mod terminal_cleanup_action_compatibility;
#[path = "../terminal_launch.rs"]
mod terminal_launch;
#[path = "../terminal_lifecycle_harness.rs"]
mod terminal_lifecycle_harness;
#[path = "../terminal_reconciliation.rs"]
mod terminal_reconciliation;
#[path = "../terminal_resume_launch.rs"]
mod terminal_resume_launch;
#[path = "../terminal_resume_query.rs"]
mod terminal_resume_query;
#[path = "../tmux_adapter.rs"]
mod tmux_adapter;
#[path = "../tmux_viewer.rs"]
mod tmux_viewer;

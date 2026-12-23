//! Integration tests for the provider slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod claude_directory_trust;
mod claude_global_mcp;
mod claude_global_mcp_environment;
mod codex_directory_trust;
mod codex_global_mcp;
mod codex_global_mcp_environment;
mod codex_global_mcp_file_safety;
mod codex_run_mcp_profile;
mod contract;
mod directory_trust;
mod skill_availability;

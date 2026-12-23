//! Integration tests for the launch slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod codex_mcp_precedence;
mod gemini_directory_trust;
mod instant_naming_authority;
mod instant_naming_launch;
mod interactive_launch_authority;
mod launch_fixture;
mod run_launch_paths;
mod stage_skill_warning;
mod workflow_profile_launch;

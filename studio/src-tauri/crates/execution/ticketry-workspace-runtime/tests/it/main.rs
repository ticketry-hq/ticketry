//! Integration tests for the workspace-runtime slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

#[path = "../../../../../tests/common/execution_legacy_fixture.rs"]
mod execution_legacy_fixture;
mod integrated_run_cleanup;
mod post_integration_status;
mod root_capabilities;
mod run_worktree_integration;
mod slice4_ownership_handoff;
mod worktree_edition_policy;
mod worktree_metadata_adoption;

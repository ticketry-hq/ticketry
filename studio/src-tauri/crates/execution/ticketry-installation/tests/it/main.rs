//! Integration tests for the installation slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

#[path = "../../../../../tests/final_schema_migration_chain/support.rs"]
mod final_schema_support;
mod installation_import;
mod sprint_migration_chain;
mod sprint_rank_migration_chain;
mod sprint_suggestion_cleanup_restoration;

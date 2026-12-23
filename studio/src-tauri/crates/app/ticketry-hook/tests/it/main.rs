//! Integration tests for the hook slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod cli;
mod mcp_bridge;
#[path = "../../../../../tests/common/mcp_database.rs"]
mod mcp_database;
mod mcp_global_bridge;
mod mcp_global_runtime;
mod mcp_runtime;
mod mcp_typed_tools;

//! Integration tests for the Codex app-server slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod mcp_isolation;
mod resident_client;

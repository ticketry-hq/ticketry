//! Integration tests for the planner slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod lifecycle;
mod live_database;

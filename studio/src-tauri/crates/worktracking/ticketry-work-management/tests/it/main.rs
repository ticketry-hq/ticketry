//! Integration tests for the work-management slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod launch_skill_availability;
mod root_expansion;

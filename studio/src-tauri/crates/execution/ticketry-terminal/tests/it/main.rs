//! Integration tests for the terminal slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod chat_host_launch_guard;
mod chat_ticket_launch;
mod crash_safe_launch_reconciliation;
mod dispatch_acknowledgement;
#[path = "../../../../../tests/common/execution_legacy_fixture.rs"]
mod execution_legacy_fixture;
mod launch_initial_lifecycle;
mod stage_skill_warning;
mod terminal_persistence_adoption;
mod terminal_run_host;

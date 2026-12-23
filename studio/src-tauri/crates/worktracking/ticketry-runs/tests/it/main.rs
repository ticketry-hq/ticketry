//! Integration tests for the runs slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod attempt_outcome_contention;
mod chat_run_end;
mod launch_host;
mod launch_lease_renew;
mod launch_preparation_contention;
#[path = "../../../../../tests/common/runs_status_fixture.rs"]
mod runs_status_fixture;
mod runtime_cwd;

//! Integration tests for the GraphQL schema slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod model_write_contention;
mod module_rename_graphql;
mod onboarding_project_order;
mod onboarding_write_contention;
mod sprint_goal_crud;
mod sprint_lifecycle_sequence_facts;
mod sprint_membership_facts;
mod sprint_planning_graphql;
mod sprint_planning_support;
mod sprint_reorder_graphql;
mod sprint_run_identity;
mod sprint_sequence_graphql;
mod sprint_suggestion_eligibility;
mod sprint_suggestion_recording;
mod sprint_suggestion_transitions;
mod terminal_launch_composition;

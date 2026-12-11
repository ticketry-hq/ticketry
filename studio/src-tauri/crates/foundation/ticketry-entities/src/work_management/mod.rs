//! SeaORM WorkTracker mappings; sprint is generated from its Rust migrations.

mod sprint_behavior;
pub(crate) mod sprint_status;

pub mod agent_model;
pub mod agent_model_reasoning_level;
pub mod attachment;
pub mod issue;
pub mod issue_blocker;
pub mod issue_label;
pub mod issue_type;
pub mod issue_type_transition;
pub mod label;
pub mod launch_binding;
pub mod launch_policy_decision;
pub mod launch_policy_rejection;
pub mod module_presentation;
pub mod project;
pub mod provider;
pub mod reasoning_level;
pub mod sprint;
pub mod sprint_goal;
pub mod sprint_suggestion;
pub mod state;
pub mod ticket_history;
pub mod transition_occurrence;

/// Register the generated WorkTracker read graph. Audited writes are installed
/// separately by `work_management::graphql`, one operation at a time; every
/// other generated mutation remains private.
pub fn register_entity_modules(mut builder: seaography::Builder) -> seaography::Builder {
    seaography::register_entity!(builder, project, mutation: false);
    seaography::register_entity!(builder, state, mutation: false);
    seaography::register_entity!(builder, sprint, mutation: false);
    seaography::register_entity!(builder, sprint_goal, mutation: false);
    seaography::register_entity!(builder, sprint_suggestion, mutation: false);
    seaography::register_entity!(builder, issue_type, mutation: false);
    seaography::register_entity!(builder, issue, mutation: false);
    seaography::register_entity!(builder, module_presentation, mutation: false);
    seaography::register_entity!(builder, issue_blocker, mutation: false);
    seaography::register_entity!(builder, issue_label, mutation: false);
    seaography::register_entity!(builder, label, mutation: false);
    seaography::register_entity!(builder, attachment, mutation: false);
    seaography::register_entity!(builder, issue_type_transition, mutation: false);
    seaography::register_entity!(builder, launch_binding, mutation: false);
    seaography::register_entity!(builder, provider, mutation: false);
    seaography::register_entity!(builder, agent_model, mutation: false);
    seaography::register_entity!(builder, agent_model_reasoning_level, mutation: false);
    seaography::register_entity!(builder, reasoning_level, mutation: false);
    seaography::register_entity!(builder, transition_occurrence, mutation: false);
    // The WorkTracker ticket-history GraphQL audit records all four private writes.
    seaography::register_entity!(builder, ticket_history, mutation: false);
    crate::board::register_read_graph(builder)
}

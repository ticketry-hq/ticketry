//! Integration tests for the agent-execution slice.
//!
//! Every file in `tests/` links its own binary against the whole
//! dependency graph, so this crate's integration tests share one.

mod chat_delivery;
mod chat_host_acceptance;
mod chat_host_fake;
mod chat_module_checkout;
mod chat_startup_grace;
mod execution_graph_facts;
mod launch_delivery;
mod launch_delivery_replay;
mod launch_delivery_routing;
mod post_integration_handoff;
mod stage_pipeline_chat_incumbent;
mod post_integration_handoff_chat;
mod post_integration_workflow;
mod run_ending;
mod run_item_chat_follow_up;
mod run_item_chat_preflight;
mod run_now_chat_preflight;
mod run_now_conversion;
mod run_now_fixture;
mod run_now_service;
mod thread_retitle_after_restart;
mod thread_retitle_on_transition;
mod thread_retitle_ordering;

mod stage_pipeline_base;
mod stage_pipeline_fixture;
mod stage_pipeline_merge;
mod stage_pipeline_schema_upgrade;

mod stage_pipeline_recovery;
mod stage_pipeline_restart;

mod integrated_cleanup_reconciliation;

mod stage_pipeline_startup;

mod stage_pipeline_orphan;

mod stage_pipeline_cleanup;

mod stage_pipeline_lifecycle;

mod post_integration_success_recovery;
mod post_integration_success_retry;

mod stage_pipeline_shell_recovery;

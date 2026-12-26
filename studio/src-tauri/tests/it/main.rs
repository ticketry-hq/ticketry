//! The root package's shared integration-test binary.
//!
//! Every test target links its own binary against the whole application, so
//! the cross-slice tests share this one. The files stay in `tests/`; each is a
//! module here, so `cargo test --test it <file>::` runs one of them.
//!
//! These tests run as threads of one process. A test that changes environment
//! variables, installs a global logger or otherwise needs its process to itself
//! is a `[[test]]` target in `Cargo.toml` instead; one that holds the tmux
//! environment lock belongs in `tests/terminal/main.rs`.
//! `test_target_layout` fails when a file is in neither place.

#[path = "../agent_run_lifecycle.rs"]
mod agent_run_lifecycle;
#[path = "../agent_runs_chat_host_scope_graphql.rs"]
mod agent_runs_chat_host_scope_graphql;
#[path = "../automation_attempts.rs"]
mod automation_attempts;
#[path = "../board_conversation_presence.rs"]
mod board_conversation_presence;
#[path = "../board_number_reserve.rs"]
mod board_number_reserve;
#[path = "../board_run_presence.rs"]
mod board_run_presence;
#[path = "../catalog_registry_installation.rs"]
mod catalog_registry_installation;
#[path = "../codex_6_1_catalog.rs"]
mod codex_6_1_catalog;
#[path = "../crash_report_metadata.rs"]
mod crash_report_metadata;
#[path = "../crate_tier_layout.rs"]
mod crate_tier_layout;
#[path = "../design_document_graphql.rs"]
mod design_document_graphql;
#[path = "../document_discovery.rs"]
mod document_discovery;
#[path = "../document_save.rs"]
mod document_save;
#[path = "../edition_feature_guard.rs"]
mod edition_feature_guard;
#[path = "../execution_claim_runtime_evidence.rs"]
mod execution_claim_runtime_evidence;
#[path = "../execution_persistence_adoption.rs"]
mod execution_persistence_adoption;
#[path = "../final_schema_migration_chain.rs"]
mod final_schema_migration_chain;
#[path = "../global_mcp_setup_settings_graphql.rs"]
mod global_mcp_setup_settings_graphql;
#[path = "../graphql_foundation.rs"]
mod graphql_foundation;
#[path = "../graphql_mutation_surface.rs"]
mod graphql_mutation_surface;
#[path = "../graphql_view_registration_contract.rs"]
mod graphql_view_registration_contract;
#[path = "../installation_adoption.rs"]
mod installation_adoption;
#[path = "../installation_classification.rs"]
mod installation_classification;
#[path = "../installation_preflight.rs"]
mod installation_preflight;
#[path = "../installation_preflight_chat_host.rs"]
mod installation_preflight_chat_host;
#[path = "../instant_conversation_title_graphql.rs"]
mod instant_conversation_title_graphql;
#[path = "../instant_launch_settings_graphql.rs"]
mod instant_launch_settings_graphql;
#[path = "../instant_naming_persistence.rs"]
mod instant_naming_persistence;
#[path = "../instant_provider_session_status.rs"]
mod instant_provider_session_status;
#[path = "../instant_run_ticket_graphql.rs"]
mod instant_run_ticket_graphql;
#[path = "../keybinding_settings_graphql.rs"]
mod keybinding_settings_graphql;
#[path = "../launch_binding_policy.rs"]
mod launch_binding_policy;
#[path = "../launch_policy_resolution.rs"]
mod launch_policy_resolution;
#[path = "../mcp_kill_failure.rs"]
mod mcp_kill_failure;
#[path = "../module_graph.rs"]
mod module_graph;
#[path = "../module_links.rs"]
mod module_links;
#[path = "../module_presentation_graphql.rs"]
mod module_presentation_graphql;
#[path = "../planning_caller_root_contract.rs"]
mod planning_caller_root_contract;
#[path = "../prepared_launch_effects.rs"]
mod prepared_launch_effects;
#[path = "../project_aggregate_delete.rs"]
mod project_aggregate_delete;
#[path = "../project_onboarding_migration.rs"]
mod project_onboarding_migration;
#[path = "../provider_catalog.rs"]
mod provider_catalog;
#[path = "../reviewed_default_colors.rs"]
mod reviewed_default_colors;
#[path = "../run_host_upgrade.rs"]
mod run_host_upgrade;
#[path = "../run_status_stream.rs"]
mod run_status_stream;
#[path = "../run_status_subscription.rs"]
mod run_status_subscription;
#[path = "../runs_graphql_contract.rs"]
mod runs_graphql_contract;
#[path = "../runs_persistence.rs"]
mod runs_persistence;
#[path = "../settings_persistence.rs"]
mod settings_persistence;
#[path = "../shared_build_settings.rs"]
mod shared_build_settings;
#[path = "../ship_record_persistence.rs"]
mod ship_record_persistence;
#[path = "../slice3_ownership_handoff.rs"]
mod slice3_ownership_handoff;
#[path = "../slice5_seaography_aggregate_audit.rs"]
mod slice5_seaography_aggregate_audit;
#[path = "../sprint_discovery_edition.rs"]
mod sprint_discovery_edition;
#[path = "../sprint_planning_graphql.rs"]
mod sprint_planning_graphql;
#[path = "../sprint_relations_graphql.rs"]
mod sprint_relations_graphql;
#[path = "../stage_pipeline_retry_mcp.rs"]
mod stage_pipeline_retry_mcp;
#[path = "../startup_adoption.rs"]
mod startup_adoption;
#[path = "../startup_compaction_schedule.rs"]
mod startup_compaction_schedule;
#[path = "../status_compaction_and_reset.rs"]
mod status_compaction_and_reset;
#[path = "../story_sprint_choices_graphql.rs"]
mod story_sprint_choices_graphql;
#[path = "../story_sprint_index_graphql.rs"]
mod story_sprint_index_graphql;
#[path = "../terminal_output_activity.rs"]
mod terminal_output_activity;
#[path = "../terminal_session_graphql.rs"]
mod terminal_session_graphql;
#[path = "../test_target_layout.rs"]
mod test_target_layout;
#[path = "../tmux_session_naming.rs"]
mod tmux_session_naming;
#[path = "../transition_occurrences.rs"]
mod transition_occurrences;
#[path = "../two_board_backends.rs"]
mod two_board_backends;
#[path = "../viewer_ownership.rs"]
mod viewer_ownership;
#[path = "../work_item_ended_runs_graphql.rs"]
mod work_item_ended_runs_graphql;
#[path = "../work_management_adoption.rs"]
mod work_management_adoption;
#[path = "../work_management_commands.rs"]
mod work_management_commands;
#[path = "../work_management_generated_mutation_audit.rs"]
mod work_management_generated_mutation_audit;
#[path = "../work_management_graphql.rs"]
mod work_management_graphql;
#[path = "../work_management_schema_contract.rs"]
mod work_management_schema_contract;
#[path = "../work_management_status_facts.rs"]
mod work_management_status_facts;
#[path = "../workflow_color_adoption.rs"]
mod workflow_color_adoption;
#[path = "../workspace_operation_journal.rs"]
mod workspace_operation_journal;
#[path = "../workspace_operation_settle_contention.rs"]
mod workspace_operation_settle_contention;
#[path = "../workspace_tab_order_migration.rs"]
mod workspace_tab_order_migration;
#[path = "../worktree_changes.rs"]
mod worktree_changes;
#[path = "../worktree_generated_mutation_audit.rs"]
mod worktree_generated_mutation_audit;
#[path = "../worktree_live_status.rs"]
mod worktree_live_status;

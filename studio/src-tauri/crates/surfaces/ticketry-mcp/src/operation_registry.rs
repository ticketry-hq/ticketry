//! Which MCP tools are provider-owned custom mutations, and why generated
//! database CRUD cannot serve them.
//!
//! Every other write this listener dispatches lands in a Ticketry table through
//! work-management commands over SeaORM. The tools recorded here do not, so
//! each one carries the gap it fills and the tests that keep it honest.

pub(super) struct ProviderMutationRegistration {
    /// The MCP tool name, exactly as the tool surface publishes it.
    pub field: &'static str,
    pub generated_gap: &'static str,
    pub implementation: &'static str,
    pub parity_test: &'static str,
    pub safety_test: &'static str,
}

pub(super) const PROVIDER_MUTATIONS: &[ProviderMutationRegistration] =
    &[ProviderMutationRegistration {
        field: "rename_codex_thread",
        generated_gap: "Codex owns thread names in its own on-disk state, outside every Ticketry table, so Seaography-generated model CRUD has no row to write and no entity to register.",
        implementation: "InstantRunTicketTitleService::rename_thread over the one resident CodexAppServerClient, reached through codex_thread_rename.",
        parity_test: "mcp_acceptance::codex_rename::an_authorized_client_renames_a_thread_through_the_resident_app_server",
        safety_test: "mcp_acceptance::codex_rename::rename_refusals_stay_structured_and_private",
    }, ProviderMutationRegistration {
        field: "delegate_to_subtask",
        generated_gap: "T3 owns the delegated task and the child thread it starts from the parent's running turn; Ticketry has no row to create for them, and Seaography-generated model CRUD cannot send T3's delegated_task.request, verify the child against both projections, or bind the child's Agent Run only after that verification. The Ticketry writes (the t3_delegations journal row and the child's run and launch effect) go through the Runs launch transaction, never generated CRUD.",
        implementation: "delegation_tools::delegate_to_subtask scopes the subtask to the authenticated parent and asks the launch policy; ChatRunHost::delegate_subtask reserves, sends, verifies and binds through delegation_journal and delegation_bind.",
        parity_test: "mcp_acceptance::delegation::a_ticket_chat_delegates_its_own_subtask_with_identities_from_its_run; ticketry-chat-host delegation_service::tests::a_delegation_binds_one_task_run_to_the_verified_child",
        safety_test: "mcp_acceptance::delegation::delegation_refuses_targets_and_callers_outside_the_parents_ticket; ticketry-chat-host delegation_service::tests::a_child_that_contradicts_the_request_is_never_bound",
    }];

/// Named orchestration that cannot be expressed as generated model CRUD.
pub(super) struct ExecutionOperationRegistration {
    pub field: &'static str,
    pub generated_gap: &'static str,
    pub implementation: &'static str,
    pub parity_test: &'static str,
    pub safety_test: &'static str,
}

pub(super) const EXECUTION_OPERATIONS: &[ExecutionOperationRegistration] = &[ExecutionOperationRegistration {
    field: "complete_pipeline_step",
    generated_gap: "Completion binds the authenticated active run, executes checks, integrates Git worktrees and advances the configured success transition. Generated model CRUD, database constraints and hooks cannot own terminal or Git side effects or authenticate current-run identity. SeaORM retains transactional step admission behind the smallest engine-owned completion seam.",
    implementation: "pipeline_tools::complete uses only the authenticated principal; StagePipelineService::complete advances the immutable pipeline snapshot through checks and integration.",
    parity_test: "stage_pipeline_lifecycle; stage_pipeline_merge",
    safety_test: "edition_tests::complete_pipeline_step_is_core_only_and_requires_current_run_authority; stage_pipeline_recovery",
}, ExecutionOperationRegistration {
    field: "retry_stage_pipeline_step",
    generated_gap: "Retry must stop a timed-out agent before atomically retaining the checkout and immutable pipeline snapshot, preserving exhausted attempt evidence, and entering the current step with a fresh budget. Seaography model create/update and database constraints cannot perform terminal cleanup or queue admission; unrestricted pipeline row writes would bypass those invariants. SeaORM remains the transaction owner behind the smallest project-scoped retry orchestration seam.",
    implementation: "pipeline_tools::retry scopes the owning work item; StagePipelineService::retry performs cleanup and resume_storage::replace atomically replaces the held pipeline before advance re-enters the queue.",
    parity_test: "stage_pipeline_merge::retry_held_merge_keeps_checkout_and_restores_three_attempt_budget",
    safety_test: "stage_pipeline_lifecycle::retry_keeps_timeout_held_when_old_agent_cleanup_fails; edition_tests::retry_stage_pipeline_step_has_a_closed_core_only_socket_contract",
}];

/// Hold the record equal to the live tool surface. Startup runs this beside the
/// duplicate-name check, so a registered provider mutation that loses its tool
/// — or a second one added without evidence — fails before the socket binds.
pub(super) fn assert_complete(tools: &[rmcp::model::Tool]) -> Result<(), String> {
    for registration in PROVIDER_MUTATIONS {
        if !tools
            .iter()
            .any(|tool| tool.name.as_ref() == registration.field)
        {
            return Err(format!(
                "{} is recorded as a provider-owned MCP mutation but is not a registered tool.",
                registration.field
            ));
        }
        if registration.generated_gap.is_empty()
            || registration.implementation.is_empty()
            || registration.parity_test.is_empty()
            || registration.safety_test.is_empty()
        {
            return Err(format!(
                "{} is missing its generated-CRUD exception evidence.",
                registration.field
            ));
        }
    }
    let enabled = ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines);
    for registration in EXECUTION_OPERATIONS {
        let visible = tools
            .iter()
            .any(|tool| tool.name.as_ref() == registration.field);
        if visible != enabled {
            return Err(format!(
                "{} execution registration disagrees with the edition's tool surface.",
                registration.field
            ));
        }
        if registration.generated_gap.is_empty()
            || registration.implementation.is_empty()
            || registration.parity_test.is_empty()
            || registration.safety_test.is_empty()
        {
            return Err(format!(
                "{} is missing its generated-CRUD exception evidence.",
                registration.field
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codex_rename_and_subtask_delegation_are_the_only_provider_owned_mutations() {
        let fields: Vec<&str> = PROVIDER_MUTATIONS.iter().map(|row| row.field).collect();
        assert_eq!(fields, ["rename_codex_thread", "delegate_to_subtask"]);
        assert!(PROVIDER_MUTATIONS
            .iter()
            .all(|row| row.generated_gap.contains("Seaography-generated model CRUD")));
    }

    #[test]
    fn every_provider_owned_mutation_is_a_registered_tool_with_evidence() {
        assert_complete(&super::super::tool_surface::published_tools()).unwrap();
    }
    #[test]
    fn execution_retry_registration_matches_its_edition_tool_surface() {
        let mut tools = super::super::tool_surface::published_tools();
        assert_complete(&tools).unwrap();
        if ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            tools.retain(|tool| tool.name.as_ref() != "retry_stage_pipeline_step");
            assert!(assert_complete(&tools)
                .unwrap_err()
                .contains("retry_stage_pipeline_step"));
        }
    }
}

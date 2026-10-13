//! Provider discovery exposes retry only in the edition with stage pipelines.
#[test]
fn retry_stage_pipeline_step_is_discoverable_in_core() {
    let available = ticketry_mcp::allowed_provider_operations();
    assert_eq!(
        available
            .iter()
            .any(|name| name == "retry_stage_pipeline_step"),
        ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines)
    );
}

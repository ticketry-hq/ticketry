//! Save-time pipeline validation shared by GraphQL and workflow MCP writes.
use crate::work_management::{
    commands::CommandError,
    stage_pipeline::{StagePipelineDefinition, StagePipelineStepKind},
};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use ticketry_entities::issue_type_transition;

pub(super) async fn validate(
    database: &impl ConnectionTrait,
    type_id: &str,
    state_id: &str,
    value: serde_json::Value,
) -> Result<Option<serde_json::Value>, CommandError> {
    let mut pipeline: StagePipelineDefinition = serde_json::from_value(value)
        .map_err(|error| CommandError::field("pipeline", format!("Invalid pipeline: {error}")))?;
    if pipeline
        .steps
        .iter()
        .any(|step| step.kind == StagePipelineStepKind::Merge)
    {
        return Err(CommandError::Rejected {
            code: "reserved_pipeline_step_kind",
            field: Some("pipeline"),
            message: "Merge steps are reserved for Ticketry and cannot be authored.".to_owned(),
        });
    }
    if pipeline.steps.is_empty() {
        return Ok(None);
    }
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return Err(CommandError::Rejected {
            code: "edition_feature_unavailable",
            field: Some("pipeline"),
            message: "Stage pipelines require the core edition.".to_owned(),
        });
    }
    if pipeline.version != 1 {
        return Err(CommandError::field(
            "pipeline",
            "Unsupported pipeline version.",
        ));
    }
    let success = super::super::identifiers::database_uuid(&pipeline.success_state_id, "pipeline")?;
    let edge = issue_type_transition::Entity::find()
        .filter(issue_type_transition::Column::IssueTypeId.eq(type_id))
        .filter(issue_type_transition::Column::FromStateId.eq(state_id))
        .filter(issue_type_transition::Column::ToStateId.eq(&success))
        .filter(issue_type_transition::Column::AgentAllowed.eq(true))
        .one(database)
        .await?;
    if edge.is_none() {
        return Err(CommandError::field(
            "pipeline",
            "Pipeline success state must be an agent-allowed outgoing workflow edge.",
        ));
    }
    pipeline.success_state_id = uuid::Uuid::parse_str(&success).unwrap().to_string();
    let mut ids = std::collections::HashSet::new();
    for step in &mut pipeline.steps {
        if step.id.is_empty() {
            step.id = uuid::Uuid::new_v4().to_string();
        }
        step.id = uuid::Uuid::parse_str(&step.id)
            .map_err(|_| CommandError::field("pipeline", "Pipeline step id must be a UUID."))?
            .to_string();
        if !ids.insert(step.id.clone()) {
            return Err(CommandError::field(
                "pipeline",
                "Pipeline step ids must be unique.",
            ));
        }
        step.name = step.name.trim().to_owned();
        if step.name.is_empty() {
            return Err(CommandError::field(
                "pipeline",
                "Pipeline step name is required.",
            ));
        }
        let mut skills = std::collections::HashSet::new();
        step.skills = std::mem::take(&mut step.skills)
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .filter(|s| skills.insert(s.clone()))
            .collect();
        match step.kind {
            StagePipelineStepKind::Agent => {
                if step.prompt.as_deref().is_none_or(|s| s.trim().is_empty())
                    && step.skills.is_empty()
                {
                    return Err(CommandError::field(
                        "pipeline",
                        "Agent step needs a prompt or skills.",
                    ));
                }
                if step.command.is_some() || step.timeout_seconds.is_some() {
                    return Err(CommandError::field(
                        "pipeline",
                        "Agent steps cannot contain shell configuration.",
                    ));
                }
            }
            StagePipelineStepKind::Shell => {
                if step.command.as_deref().is_none_or(|s| s.trim().is_empty()) {
                    return Err(CommandError::field(
                        "pipeline",
                        "Shell command is required.",
                    ));
                }
                if !(10..=14400).contains(&step.timeout_seconds.unwrap_or(1800)) {
                    return Err(CommandError::field(
                        "pipeline",
                        "Shell timeout must be between 10 and 14400 seconds.",
                    ));
                }
                if step.prompt.is_some() || !step.skills.is_empty() {
                    return Err(CommandError::field(
                        "pipeline",
                        "Shell steps cannot contain agent configuration.",
                    ));
                }
            }
            StagePipelineStepKind::Merge => unreachable!(),
        }
    }
    Ok(Some(serde_json::to_value(pipeline).map_err(|error| {
        CommandError::field("pipeline", error.to_string())
    })?))
}

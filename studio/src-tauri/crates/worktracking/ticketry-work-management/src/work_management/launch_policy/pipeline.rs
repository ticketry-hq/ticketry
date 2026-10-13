//! Immutable claim-time pipeline snapshot and Ticketry-owned merge suffix.
use super::{LaunchPolicyDecision, LaunchPolicyError};
use crate::work_management::stage_pipeline::{
    StagePipelineDefinition, StagePipelineStep, StagePipelineStepKind,
};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter,
    Statement,
};
use ticketry_entities::{issue_type_transition, worktree};

/// Append Ticketry's Merge suffix after placement establishes a child's owned
/// run worktree. The existing decision's immutable authored policy is retained.
/// Repeating the placement handoff never appends a second Merge step.
pub async fn append_run_worktree_merge(
    database: &DatabaseConnection,
    decision: &mut LaunchPolicyDecision,
) -> Result<(), LaunchPolicyError> {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        decision.pipeline = None;
        return Ok(());
    }
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='worktrees'".to_owned(),
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(());
    }
    let owned = worktree::Entity::find()
        .filter(worktree::Column::TaskId.eq(super::rows::compact_uuid(&decision.task_id)))
        .filter(worktree::Column::Ephemeral.eq(true))
        .filter(worktree::Column::Status.is_in(["active", "conflict"]))
        .one(database)
        .await?
        .is_some();
    if !owned {
        return Ok(());
    }
    if decision.pipeline.as_ref().is_some_and(|p| {
        p.steps
            .last()
            .is_some_and(|s| s.kind == StagePipelineStepKind::Merge)
    }) {
        return Ok(());
    }
    if decision.pipeline.is_none() {
        let edges = issue_type_transition::Entity::find()
            .filter(
                issue_type_transition::Column::IssueTypeId
                    .eq(super::rows::compact_uuid(&decision.issue_type_id)),
            )
            .filter(
                issue_type_transition::Column::FromStateId
                    .eq(super::rows::compact_uuid(&decision.state_id)),
            )
            .filter(issue_type_transition::Column::AgentAllowed.eq(true))
            .all(database)
            .await?;
        decision.pipeline = Some(StagePipelineDefinition {
            version: 1,
            success_state_id: if edges.len() == 1 {
                super::rows::canonical_uuid(&edges[0].to_state_id)
            } else {
                String::new()
            },
            steps: vec![StagePipelineStep {
                id: uuid::Uuid::new_v4().to_string(),
                kind: StagePipelineStepKind::Agent,
                name: "Stage work".to_owned(),
                prompt: Some(decision.prompt.clone()),
                skills: decision.stage_skills.clone(),
                command: None,
                timeout_seconds: None,
            }],
        });
    }
    let snapshot = decision.pipeline.as_mut().unwrap();
    if snapshot
        .steps
        .iter()
        .any(|step| step.kind == StagePipelineStepKind::Merge)
    {
        return Err(LaunchPolicyError::rejected(
            "invalid_pipeline",
            "Merge must be the final pipeline step.",
        ));
    }
    snapshot.steps.push(StagePipelineStep::merge());
    Ok(())
}

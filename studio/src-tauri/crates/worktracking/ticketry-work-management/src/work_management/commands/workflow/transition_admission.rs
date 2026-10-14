//! Origin-aware workflow admission and its transaction-scoped preparation.
//!
//! Keep policy checks and any admission effects here, after the command takes
//! the project writer lock and before its row mutation or fact recording.
//! `CommandError` is the typed refusal shared by existing transition callers.

use std::collections::HashSet;

use sea_orm::{ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter};
use ticketry_entities::{issue, issue_type, issue_type_transition, state};

use super::super::super::identifiers::database_uuid;
use super::super::super::CommandError;
use super::{TransitionCausation, TransitionExpectation, TransitionOrigin};

pub(super) struct AdmittedTransition {
    pub(super) from: Option<state::Model>,
    pub(super) target: state::Model,
    pub(super) handoff: bool,
    pub(super) converted_type_id: Option<String>,
}

/// `None` is an already-current destination, after expectation validation.
pub(super) async fn admit(
    transaction: &DatabaseTransaction,
    current: &issue::Model,
    kind: &issue_type::Model,
    target_id: &str,
    origin: TransitionOrigin,
    expectation: Option<&TransitionExpectation>,
) -> Result<Option<AdmittedTransition>, CommandError> {
    let mut converted_type_id = None;
    if let Some(expected) = expectation {
        let source_id = database_uuid(&expected.source_state_id, "source_state_id")?;
        if current.state_id.as_deref() != Some(source_id.as_str())
            || current.state_revision != expected.work_item_revision
            || kind.workflow_revision != expected.workflow_revision
            || kind.name != "Story"
        {
            eprintln!("RUNNOW_GUARD current_state={:?} expected_source={:?} rev={} expected_rev={} wf={} expected_wf={} kind={}", current.state_id, source_id, current.state_revision, expected.work_item_revision, kind.workflow_revision, expected.workflow_revision, kind.name);
            return Err(CommandError::StaleRevision(
                "The Work Item or its workflow changed after preflight.".to_owned(),
            ));
        }
        if expected.request_identity.trim().is_empty() {
            return Err(CommandError::validation(
                "A guarded transition requires a request identity.",
            ));
        }
        match &expected.causation {
            TransitionCausation::RunNow {
                launch_policy_decision_id,
                ..
            } if launch_policy_decision_id.trim().is_empty() => {
                return Err(CommandError::validation(
                    "Run Now causation requires a launch policy decision.",
                ));
            }
            TransitionCausation::RunNow {
                destination_issue_type_id,
                destination_workflow_revision,
                ..
            } => {
                super::super::refuse_run_now_with_subtasks(transaction, &current.id).await?;
                converted_type_id = Some(
                    super::super::run_now_conversion::claim_destination_type(
                        transaction,
                        &current.project_id,
                        destination_issue_type_id,
                        *destination_workflow_revision,
                        target_id,
                    )
                    .await?,
                );
            }
        }
    }
    let from = match &current.state_id {
        Some(state_id) => state::Entity::find_by_id(state_id).one(transaction).await?,
        None => None,
    };
    let target = state::Entity::find_by_id(target_id)
        .filter(state::Column::ProjectId.eq(&current.project_id))
        .one(transaction)
        .await?
        .ok_or_else(|| {
            invalid_transition(
                "No such state in this project.",
                "unknown_state",
                from.as_ref(),
                None,
            )
        })?;
    if current.state_id.as_deref() == Some(target.id.as_str()) {
        return Ok(None);
    }
    if kind.start_state_id.is_none() || from.is_none() {
        return Err(invalid_transition(
            "Published workflows require an explicit graph edge.",
            "illegal_transition",
            from.as_ref(),
            Some(&target),
        ));
    }
    let edges = issue_type_transition::Entity::find()
        .filter(issue_type_transition::Column::IssueTypeId.eq(&kind.id))
        .all(transaction)
        .await?;
    let nodes = edges
        .iter()
        .flat_map(|edge| [&edge.from_state_id, &edge.to_state_id])
        .chain(kind.start_state_id.iter())
        .collect::<HashSet<_>>();
    if !nodes.contains(&target.id) {
        let other_types = issue_type::Entity::find()
            .filter(issue_type::Column::ProjectId.eq(&current.project_id))
            .filter(issue_type::Column::Id.ne(&kind.id))
            .all(transaction)
            .await?;
        let other_ids = other_types
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        let used_elsewhere = other_types
            .iter()
            .any(|row| row.start_state_id.as_deref() == Some(&target.id))
            || (!other_ids.is_empty()
                && issue_type_transition::Entity::find()
                    .filter(issue_type_transition::Column::IssueTypeId.is_in(other_ids))
                    .filter(
                        sea_orm::sea_query::Condition::any()
                            .add(issue_type_transition::Column::FromStateId.eq(&target.id))
                            .add(issue_type_transition::Column::ToStateId.eq(&target.id)),
                    )
                    .one(transaction)
                    .await?
                    .is_some());
        return Err(invalid_transition(
            "The target is not a state in the published workflow.",
            if used_elsewhere {
                "foreign_state"
            } else {
                "unknown_state"
            },
            from.as_ref(),
            Some(&target),
        ));
    }
    let edge = edges.iter().find(|edge| {
        current.state_id.as_ref() == Some(&edge.from_state_id) && edge.to_state_id == target.id
    });
    let Some(edge) = edge else {
        return Err(invalid_transition(
            "The published workflow does not allow this state change.",
            "illegal_transition",
            from.as_ref(),
            Some(&target),
        ));
    };
    if origin != TransitionOrigin::Human && !edge.agent_allowed {
        return Err(invalid_transition(
            "This workflow edge is human-only; agents are not allowed to take it.",
            "human_only_transition",
            from.as_ref(),
            Some(&target),
        ));
    }

    if origin == TransitionOrigin::Human {
        super::super::pipeline_admission::cancel_for_human_move(
            transaction,
            &current.id,
            &current.project_id,
        )
        .await?;
    }

    Ok(Some(AdmittedTransition {
        from,
        target,
        handoff: edge.handoff,
        converted_type_id,
    }))
}

fn invalid_transition(
    message: impl Into<String>,
    code: &'static str,
    from: Option<&state::Model>,
    to: Option<&state::Model>,
) -> CommandError {
    CommandError::InvalidTransition {
        message: message.into(),
        code,
        from_state: from.map(|state| state.name.clone()),
        to_state: to.map(|state| state.name.clone()),
    }
}

/// Preserve agent admission before workflow lookup in the writer transaction.
pub(super) async fn admit_agent_pipeline(
    transaction: &DatabaseTransaction,
    id: &str,
    origin: TransitionOrigin,
) -> Result<(), CommandError> {
    if origin == TransitionOrigin::Agent {
        super::super::pipeline_admission::admit(transaction, id).await?;
    }
    Ok(())
}

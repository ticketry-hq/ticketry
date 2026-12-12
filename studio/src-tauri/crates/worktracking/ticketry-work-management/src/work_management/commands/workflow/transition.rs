use crate::work_management::database::begin_write;

use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction,
    EntityTrait, QueryFilter, Set,
};

use super::super::identifiers::database_uuid;
use super::super::status_facts::{
    record_work_item, stamp, WorkFactRecorder, WorkItemChange, WorkItemFact, WorkItemIdentity,
};
use super::super::CommandError;
use super::super::{arrival_rank, fractional_rank};
use super::remote::{self, BoardWorkflowOutcome, BoardWorkflowRequest};
use crate::work_management::transition_occurrences::{self, NewTransitionOccurrence};
use ticketry_entities::{issue, issue_type, launch_binding, project};

#[path = "transition_admission.rs"]
mod admission;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOrigin {
    Human,
    Agent,
    /// Ticketry owns this completion move; it still requires agent permission.
    Pipeline,
}

#[derive(Debug, Clone)]
pub struct TransitionWorkItem {
    pub id: String,
    pub target_state_id: String,
    pub origin: TransitionOrigin,
}

#[derive(Debug, Clone)]
pub struct TransitionExpectation {
    pub source_state_id: String,
    pub work_item_revision: i64,
    pub workflow_revision: i32,
    pub request_identity: String,
    pub causation: TransitionCausation,
}

#[derive(Debug, Clone)]
pub enum TransitionCausation {
    /// Run Now also converts the Story to the preflight destination type,
    /// pinned at the workflow revision its launch policy was resolved from.
    RunNow {
        launch_policy_decision_id: String,
        destination_issue_type_id: String,
        destination_workflow_revision: i32,
    },
}

pub async fn transition(
    database: &DatabaseConnection,
    input: TransitionWorkItem,
    facts: Option<&WorkFactRecorder>,
) -> Result<String, CommandError> {
    transition_with_expectation(database, input, None, facts).await
}

pub async fn transition_with_expectation(
    database: &DatabaseConnection,
    input: TransitionWorkItem,
    expectation: Option<TransitionExpectation>,
    facts: Option<&WorkFactRecorder>,
) -> Result<String, CommandError> {
    transition_using(database, input, expectation, facts, None::<Unavailable>).await
}

type Unavailable = fn(
    String,
    BoardWorkflowRequest,
) -> std::future::Ready<Result<BoardWorkflowOutcome, &'static str>>;

/// Compose the authored transition with an authenticated Board transport.
/// The port is called only after admission and after releasing the writer.
pub async fn transition_with_board_workflow<F, SendRequest>(
    database: &DatabaseConnection,
    input: TransitionWorkItem,
    expectation: Option<TransitionExpectation>,
    facts: Option<&WorkFactRecorder>,
    send: SendRequest,
) -> Result<String, CommandError>
where
    SendRequest: FnMut(String, BoardWorkflowRequest) -> F,
    F: std::future::Future<Output = Result<BoardWorkflowOutcome, &'static str>>,
{
    transition_using(database, input, expectation, facts, Some(send)).await
}

async fn transition_using<F, SendRequest>(
    database: &DatabaseConnection,
    input: TransitionWorkItem,
    expectation: Option<TransitionExpectation>,
    facts: Option<&WorkFactRecorder>,
    mut send: Option<SendRequest>,
) -> Result<String, CommandError>
where
    SendRequest: FnMut(String, BoardWorkflowRequest) -> F,
    F: std::future::Future<Output = Result<BoardWorkflowOutcome, &'static str>>,
{
    let id = database_uuid(&input.id, "id")?;
    let target_id = database_uuid(&input.target_state_id, "target_state_id")?;
    let _pipeline_guard = if input.origin == TransitionOrigin::Human {
        Some(crate::work_management::lock_pipeline_work_item(&id).await)
    } else {
        None
    };
    ticketry_diagnostics::record_story_move(
        "info",
        "backend-transition-started",
        serde_json::json!({
            "id": id,
            "target_state_id": target_id,
            "origin": format!("{:?}", input.origin).to_lowercase(),
            "guarded": expectation.is_some(),
        }),
    );
    let initial = issue::Entity::find_by_id(&id)
        .one(database)
        .await?
        .ok_or_else(|| CommandError::NotFound("Work item not found.".to_owned()))?;
    let mut continued: Option<remote::Plan> = None;
    let (transaction, current, kind, from, target, handoff, converted_type_id, destination_policy) = loop {
        let loaded = load_admitted(
            database,
            &id,
            &initial.project_id,
            &target_id,
            input.origin,
            expectation.as_ref(),
        )
        .await;
        let admitted = match (&continued, loaded) {
            (Some(plan), Err(error)) => return Err(confirmed_refusal(plan, &error.to_string())),
            (_, result) => result?,
        };
        let Some((
            transaction,
            current,
            kind,
            admission::AdmittedTransition {
                from,
                target,
                edge,
                converted_type_id,
            },
        )) = admitted
        else {
            if let Some(plan) = &continued {
                // A concurrent retry of the same move can finish first.
                if remote::committed(database, plan).await? {
                    return Ok(id);
                }
                return Err(confirmed_refusal(
                    plan,
                    "The ticket changed during delivery.",
                ));
            }
            return Ok(id);
        };
        let handoff = edge.handoff;
        let destination_policy = launch_binding::Entity::find()
            .filter(launch_binding::Column::IssueTypeId.eq(&kind.id))
            .filter(launch_binding::Column::StateId.eq(&target.id))
            .one(&transaction)
            .await?
            .filter(|binding| binding.auto_start);
        let policy_observation = destination_policy
            .as_ref()
            .map(|binding| BoardWorkflowRequest::observe_policy(&kind, &edge, &target, binding));
        let destination_auto_start = destination_policy.is_some();
        if let Some(plan) = &continued {
            if !plan
                .still_admitted(
                    &transaction,
                    &current,
                    &kind,
                    &target,
                    handoff,
                    policy_observation.as_deref(),
                )
                .await?
            {
                return Err(confirmed_refusal(
                    plan,
                    "The ticket or workflow changed during delivery.",
                ));
            }
            if !plan
                .replacement_still_covers_live_runs(&transaction)
                .await?
            {
                return Err(confirmed_refusal(
                    plan,
                    "Another Workflow chat started while the move was waiting.",
                ));
            }
        } else if target.group != "completed"
            && target.group != "cancelled"
            && destination_auto_start
        {
            if send.is_some() && converted_type_id.is_none() {
                if let Some((plan, confirmed)) = remote::pin(
                    &transaction,
                    &current,
                    &kind,
                    &target,
                    handoff,
                    policy_observation
                        .as_deref()
                        .expect("auto-start has a policy"),
                )
                .await?
                {
                    if !plan
                        .still_admitted(
                            &transaction,
                            &current,
                            &kind,
                            &target,
                            handoff,
                            policy_observation.as_deref(),
                        )
                        .await?
                    {
                        return Err(plan.refusal(
                            "workflow_state_changed",
                            "The ticket or workflow changed after the handoff was planned.",
                        ));
                    }
                    // Persist the pin before contacting the owner. Pipeline cancellation
                    // and the state move belong to the final transaction.
                    transaction.commit().await?;
                    if !confirmed {
                        remote::deliver(
                            database,
                            &plan,
                            send.as_mut().expect("the Board transport is available"),
                        )
                        .await?;
                    }
                    continued = Some(plan);
                    continue;
                }
            }
            if let Some(mac) = ticketry_runs::remote_workflow_mac(&transaction, &id).await? {
                return Err(CommandError::InvalidTransition {
                message: format!("The Workflow chat is running on {mac}. Move the ticket there to continue it."),
                code: "remote_workflow_chat",
                from_state: from.as_ref().map(|state| state.name.clone()),
                to_state: Some(target.name.clone()),
            });
            }
        }
        break (
            transaction,
            current,
            kind,
            from,
            target,
            handoff,
            converted_type_id,
            destination_policy,
        );
    };
    if input.origin == TransitionOrigin::Human {
        super::pipeline_admission::cancel_for_human_move(
            &transaction,
            &current.id,
            &current.project_id,
        )
        .await?;
    }
    let rank = if current.r#type == "task" {
        transition_rank(&transaction, &current, &target.id).await?
    } else {
        current.rank.clone()
    };
    ticketry_diagnostics::record_story_move(
        "info",
        "backend-transition-rank-computed",
        serde_json::json!({
            "id": current.id,
            "source_state_id": current.state_id,
            "target_state_id": target.id,
            "old_rank": current.rank,
            "new_rank": rank,
        }),
    );
    let revision = next_project_revision(&transaction, &current.project_id).await?;
    let old_cancelled = from
        .as_ref()
        .is_some_and(|state| state.group == "cancelled");
    let new_cancelled = target.group == "cancelled";
    let now = super::super::timestamp::now();
    let occurred_at = stamp(now);
    let mut identity = WorkItemIdentity::of(&current);
    identity.state_id = Some(target.id.clone());
    identity.is_archived = new_cancelled;
    let mut active: issue::ActiveModel = current.clone().into();
    active.state_id = Set(Some(target.id.clone()));
    if let Some(issue_type_id) = converted_type_id {
        active.issue_type_id = Set(issue_type_id);
    }
    active.rank = Set(rank.clone());
    active.state_revision = Set(revision);
    active.is_archived = Set(new_cancelled);
    active.updated_at = Set(now.clone());
    active.update(&transaction).await?;
    let mut cascaded: Vec<String> = Vec::new();
    if !old_cancelled && new_cancelled {
        cascaded = archive_descendants(&transaction, &id).await?;
    }
    record_work_item(
        facts,
        &transaction,
        identity.fact(WorkItemChange::Transitioned, revision, &occurred_at),
    )
    .await?;
    for descendant in &cascaded {
        record_work_item(
            facts,
            &transaction,
            WorkItemFact {
                project_id: &current.project_id,
                work_item_id: descendant,
                change: WorkItemChange::Archived,
                revision,
                occurred_at: &occurred_at,
                parent_id: None,
                module_id: None,
                state_id: None,
                is_archived: true,
            },
        )
        .await?;
    }
    let run_now_decision_id =
        expectation
            .as_ref()
            .and_then(|expectation| match &expectation.causation {
                TransitionCausation::RunNow {
                    launch_policy_decision_id,
                    ..
                } => Some(launch_policy_decision_id.as_str()),
            });
    let occurrence = transition_occurrences::append(
        &transaction,
        NewTransitionOccurrence {
            issue_id: &id,
            project_id: &current.project_id,
            issue_type_id: &kind.id,
            from_state_id: current
                .state_id
                .as_deref()
                .expect("published transition has a source state"),
            to_state_id: &target.id,
            from_group: &from
                .as_ref()
                .expect("published transition has a source state")
                .group,
            to_group: &target.group,
            work_item_revision: revision,
            workflow_revision: kind.workflow_revision,
            auto_start_binding: destination_policy,
            handoff,
            origin: input.origin,
            run_now_decision_id,
        },
    )
    .await?;
    crate::work_management::ticket_history::append_state_move(
        &transaction,
        &occurrence,
        &from
            .as_ref()
            .expect("published transition has a source state")
            .name,
        &target.name,
    )
    .await?;
    if let Some(plan) = &continued {
        remote::record_commit(database, &transaction, &occurrence, plan).await?;
    }
    transaction.commit().await?;
    ticketry_diagnostics::record_story_move(
        "info",
        "backend-transition-committed",
        serde_json::json!({
            "id": id,
            "target_state_id": target.id,
            "rank": rank,
            "state_revision": revision,
            "archived_descendant_count": cascaded.len(),
        }),
    );
    if let Some(facts) = facts {
        facts.wake();
    }
    Ok(id)
}

fn confirmed_refusal(plan: &remote::Plan, detail: &str) -> CommandError {
    let action = match plan.request.action {
        remote::BoardWorkflowAction::End => "The pinned Workflow chats ended.",
        remote::BoardWorkflowAction::Continue => "The pinned Workflow chat continued.",
    };
    plan.refusal(
        "remote_workflow_action_move_refused",
        &format!("{action} The ticket move was refused. {detail}"),
    )
}

async fn load_admitted(
    database: &DatabaseConnection,
    id: &str,
    project_id: &str,
    target_id: &str,
    origin: TransitionOrigin,
    expectation: Option<&TransitionExpectation>,
) -> Result<
    Option<(
        DatabaseTransaction,
        issue::Model,
        issue_type::Model,
        admission::AdmittedTransition,
    )>,
    CommandError,
> {
    let transaction = begin_write(database).await?;
    project::Entity::update_many()
        .col_expr(
            project::Column::StateRevision,
            Expr::col(project::Column::StateRevision),
        )
        .filter(project::Column::Id.eq(project_id))
        .exec(&transaction)
        .await?;
    let current = issue::Entity::find_by_id(id)
        .one(&transaction)
        .await?
        .ok_or_else(|| CommandError::NotFound("Work item not found.".to_owned()))?;
    admission::admit_agent_pipeline(&transaction, id, origin).await?;
    let kind = issue_type::Entity::find_by_id(&current.issue_type_id)
        .one(&transaction)
        .await?
        .ok_or_else(|| CommandError::NotFound("Work-item type not found.".to_owned()))?;
    ticketry_diagnostics::record_story_move(
        "info",
        "backend-transition-candidate-loaded",
        serde_json::json!({
            "id": current.id,
            "project_id": current.project_id,
            "issue_type_id": current.issue_type_id,
            "source_state_id": current.state_id,
            "target_state_id": target_id,
            "rank": current.rank,
            "state_revision": current.state_revision,
            "workflow_revision": kind.workflow_revision,
        }),
    );
    let admitted = admission::admit(
        &transaction,
        &current,
        &kind,
        target_id,
        origin,
        expectation,
    )
    .await?;
    Ok(admitted.map(|edge| (transaction, current, kind, edge)))
}

async fn transition_rank(
    transaction: &DatabaseTransaction,
    current: &issue::Model,
    target_id: &str,
) -> Result<String, CommandError> {
    let rank =
        arrival_rank::for_work_item(transaction, &current.project_id, Some(target_id)).await?;
    if rank != current.rank {
        return Ok(rank);
    }
    fractional_rank::between(None, Some(&rank))
        .map_err(|_| CommandError::validation("An existing work-item rank is invalid."))
}

async fn next_project_revision(
    transaction: &DatabaseTransaction,
    project_id: &str,
) -> Result<i64, CommandError> {
    super::super::work_items::next_revision(transaction, project_id).await
}

/// Archive the whole subtree, returning every item that left its collections.
async fn archive_descendants(
    transaction: &DatabaseTransaction,
    parent_id: &str,
) -> Result<Vec<String>, CommandError> {
    let mut archived = Vec::new();
    let mut frontier = vec![parent_id.to_owned()];
    while !frontier.is_empty() {
        let children = issue::Entity::find()
            .filter(issue::Column::ParentId.is_in(frontier))
            .all(transaction)
            .await?;
        frontier = children.iter().map(|row| row.id.clone()).collect();
        if !frontier.is_empty() {
            issue::Entity::update_many()
                .col_expr(
                    issue::Column::IsArchived,
                    sea_orm::sea_query::Expr::value(true),
                )
                .filter(issue::Column::Id.is_in(frontier.clone()))
                .exec(transaction)
                .await?;
            archived.extend(frontier.iter().cloned());
        }
    }
    Ok(archived)
}

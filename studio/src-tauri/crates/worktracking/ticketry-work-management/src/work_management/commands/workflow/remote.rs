//! Transport contract and durable author-side handoff plan.

use sea_orm::{DatabaseConnection, DatabaseTransaction};
use serde::{Deserialize, Serialize};
use ticketry_board_sync::{work_item_state_stamp, WorkItemStateStamp};
use ticketry_entities::{issue, issue_type, state, transition_occurrence};
use ticketry_runs::{board_workflow_runs, BoardWorkflowRun};
use ticketry_settings::{has_departed, local_board_actor};

use super::super::CommandError;

mod policy;
mod storage;
pub(super) use storage::committed;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardWorkflowAction {
    End,
    Continue,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BoardWorkflowRequest {
    pub person_id: String,
    pub issue_id: String,
    pub run_id: String,
    pub from_state_id: String,
    pub destination_state_id: String,
    pub source_state_stamp: Option<WorkItemStateStamp>,
    /// The author's local write guard, also needed to recover older delivery receipts.
    pub workflow_revision: i32,
    #[serde(default)]
    pub policy_observation: String,
    pub action: BoardWorkflowAction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardWorkflowOutcome {
    Ended,
    Continued,
    InFlight,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct Plan {
    pub(super) owner_id: String,
    pub(super) owner_name: String,
    pub(super) request: BoardWorkflowRequest,
    pub(super) state_revision: i64,
    pub(super) issue_type_id: String,
    pub(super) agent: Option<String>,
    #[serde(default)]
    remaining: Vec<BoardWorkflowRun>,
}

impl Plan {
    fn identity(&self) -> [sea_orm::Value; 4] {
        [
            self.request.issue_id.clone().into(),
            self.state_revision.into(),
            self.request.destination_state_id.clone().into(),
            self.request.workflow_revision.into(),
        ]
    }

    pub(super) async fn still_admitted(
        &self,
        database: &DatabaseTransaction,
        current: &issue::Model,
        kind: &issue_type::Model,
        target: &state::Model,
        handoff: bool,
        policy_observation: Option<&str>,
    ) -> Result<bool, CommandError> {
        let action_matches = match self.request.action {
            BoardWorkflowAction::End => !handoff,
            BoardWorkflowAction::Continue => handoff,
        };
        Ok(
            policy_observation == Some(self.request.policy_observation.as_str())
                && action_matches
                && current.id == self.request.issue_id
                && current.state_id.as_deref() == Some(self.request.from_state_id.as_str())
                && current.state_revision == self.state_revision
                && kind.id == self.issue_type_id
                && kind.workflow_revision == self.request.workflow_revision
                && target.id == self.request.destination_state_id
                && target.group != "completed"
                && target.group != "cancelled"
                && work_item_state_stamp(database, &current.id).await?
                    == self.request.source_state_stamp,
        )
    }

    pub(super) fn refusal(&self, code: &'static str, detail: &str) -> CommandError {
        CommandError::InvalidTransition {
            message: format!("{detail} ({})", self.owner_name),
            code,
            from_state: None,
            to_state: None,
        }
    }
}

impl Plan {
    pub(super) fn targets(
        &self,
    ) -> impl Iterator<Item = (String, String, BoardWorkflowRequest)> + '_ {
        std::iter::once((
            self.owner_id.clone(),
            self.owner_name.clone(),
            self.request.clone(),
        ))
        .chain(self.remaining.iter().map(|run| {
            let mut request = self.request.clone();
            request.run_id.clone_from(&run.run_id);
            (run.owner_id.clone(), run.owner_name.clone(), request)
        }))
    }

    pub(super) async fn replacement_still_covers_live_runs(
        &self,
        database: &DatabaseTransaction,
    ) -> Result<bool, CommandError> {
        if self.request.action != BoardWorkflowAction::End {
            return Ok(true);
        }
        let Some(local) = local_board_actor(database).await? else {
            return Ok(false);
        };
        let live = board_workflow_runs(database, &self.request.issue_id, &local).await?;
        let pinned = self
            .targets()
            .map(|(mac, _, request)| (mac, request.run_id))
            .collect::<std::collections::HashSet<_>>();
        Ok(live
            .into_iter()
            .all(|run| pinned.contains(&(run.owner_id, run.run_id))))
    }
}

pub(super) async fn pin(
    database: &DatabaseTransaction,
    current: &issue::Model,
    kind: &issue_type::Model,
    target: &state::Model,
    handoff: bool,
    policy_observation: &str,
) -> Result<Option<(Plan, bool)>, CommandError> {
    let Some(local) = local_board_actor(database).await? else {
        return Ok(None);
    };
    if has_departed(database, &local.mac_id).await? {
        return Ok(None);
    }
    if let Some((mut plan, confirmed)) = storage::load(
        database,
        &current.id,
        current.state_revision,
        &target.id,
        kind.workflow_revision,
    )
    .await?
    {
        plan.request.person_id = local.person_id;
        if plan.request.policy_observation.is_empty() {
            // Older plans carry the same local revision guard. Adopt the
            // protocol 15 observation without discarding their receipts.
            plan.request.policy_observation = policy_observation.to_owned();
            storage::save(database, &plan).await?;
        }
        return Ok(Some((plan, confirmed)));
    }

    let mut runs = board_workflow_runs(database, &current.id, &local).await?;
    if !runs.iter().any(|run| run.owner_id != local.mac_id) {
        return Ok(None);
    }
    if handoff {
        runs.sort_by(|left, right| {
            (
                left.owner_id != local.mac_id,
                std::cmp::Reverse(&left.started_at),
                &left.owner_id,
                &left.run_id,
            )
                .cmp(&(
                    right.owner_id != local.mac_id,
                    std::cmp::Reverse(&right.started_at),
                    &right.owner_id,
                    &right.run_id,
                ))
        });
        runs.truncate(1);
    } else {
        // Keep the sorted order within each group, but check remote owners
        // before ending a chat on the authoring Mac.
        runs.sort_by_key(|run| run.owner_id == local.mac_id);
    }
    let mut runs = runs.into_iter();
    let owner = runs.next().expect("a Board plan has at least one run");
    let plan = Plan {
        owner_id: owner.owner_id,
        owner_name: owner.owner_name,
        request: BoardWorkflowRequest {
            person_id: local.person_id,
            issue_id: current.id.clone(),
            run_id: owner.run_id,
            from_state_id: current
                .state_id
                .clone()
                .expect("admitted edge has a source"),
            destination_state_id: target.id.clone(),
            source_state_stamp: work_item_state_stamp(database, &current.id).await?,
            workflow_revision: kind.workflow_revision,
            policy_observation: policy_observation.to_owned(),
            action: if handoff {
                BoardWorkflowAction::Continue
            } else {
                BoardWorkflowAction::End
            },
        },
        state_revision: current.state_revision,
        issue_type_id: kind.id.clone(),
        agent: owner.agent,
        remaining: runs.collect(),
    };
    storage::save(database, &plan).await?;
    Ok(Some((plan, false)))
}

pub(super) async fn record_commit(
    database: &DatabaseConnection,
    transaction: &DatabaseTransaction,
    occurrence: &transition_occurrence::Model,
    plan: &Plan,
) -> Result<(), CommandError> {
    if plan.request.action == BoardWorkflowAction::Continue {
        let runs = ticketry_runs::RunsServices::new(database.clone());
        runs.attempts()
            .materialize_continued_in(
                transaction,
                &ticketry_runs::TransitionOccurrence {
                    occurrence_id: occurrence.occurrence_id.clone(),
                    issue_id: occurrence.issue_id.clone(),
                    project_id: occurrence.project_id.clone(),
                    from_state_id: occurrence.from_state_id.clone(),
                    to_state_id: occurrence.to_state_id.clone(),
                    workflow_revision: occurrence.workflow_revision,
                },
                plan.agent.as_deref(),
                &plan.request.run_id,
            )
            .await
            .map_err(|error| CommandError::Storage(error.to_string()))?;
    }
    storage::link_occurrence(transaction, plan, &occurrence.occurrence_id).await
}

pub(super) async fn deliver<F, SendRequest>(
    database: &DatabaseConnection,
    plan: &Plan,
    send: &mut SendRequest,
) -> Result<(), CommandError>
where
    SendRequest: FnMut(String, BoardWorkflowRequest) -> F,
    F: std::future::Future<Output = Result<BoardWorkflowOutcome, &'static str>>,
{
    let mut confirmed_ends = 0;
    for (owner, name, request) in plan.targets() {
        let end = request.action == BoardWorkflowAction::End;
        let run = request.run_id.clone();
        if end && storage::end_confirmed(database, plan, &owner, &run).await? {
            confirmed_ends += 1;
            continue;
        }
        match send(owner.clone(), request).await {
            Ok(BoardWorkflowOutcome::Ended) if end => {
                storage::confirm_end(database, plan, &owner, &run).await?;
                confirmed_ends += 1;
            }
            Ok(BoardWorkflowOutcome::Continued) if !end => {}
            Err(code @ ("workflow_chat_ended" | "workflow_chat_not_owned")) if !end => {
                storage::release_unfulfilled_handoff(database, plan).await?;
                return Err(plan.refusal(
                    code, "The selected Workflow chat is unavailable. Retry the move to select a live chat.",
                ));
            }
            result => {
                let confirmed = match confirmed_ends {
                    0 => String::new(),
                    1 => "One Workflow chat ended. ".to_owned(),
                    count => format!("{count} Workflow chats ended. "),
                };
                let code = match result {
                    Ok(BoardWorkflowOutcome::InFlight) => "remote_workflow_in_flight",
                    Err(code) => code,
                    Ok(_) => "remote_workflow_chat",
                };
                return Err(CommandError::InvalidTransition {
                    message: format!(
                        "{confirmed}Waiting for the Workflow chat on {name} to confirm its action."
                    ),
                    code,
                    from_state: None,
                    to_state: None,
                });
            }
        }
    }
    storage::confirm(database, plan).await
}

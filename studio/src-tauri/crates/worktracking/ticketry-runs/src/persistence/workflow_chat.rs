//! The one owner of the Workflow chat role (ADR 0016).
//!
//! Who asked for a run decides its role: a workflow start is always the
//! Workflow chat, and a person's start becomes it only while nothing else
//! holds the ticket's workflow. A pipeline keeps its Workflow role between
//! agent steps; a person's run added during a check must not become that
//! pipeline's next incumbent. Every query for "the ticket's Workflow chats"
//! starts from the selects here.

use sea_orm::{
    sea_query::SelectStatement, ColumnTrait, ConnectionTrait, DatabaseTransaction, DbBackend,
    DbErr, EntityTrait, QueryFilter, QuerySelect, QueryTrait, Select, Statement,
};
use ticketry_entities::{agent_run, stage_pipeline_run};

use super::LaunchIntent;

/// Who asked for a task run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunRequester {
    /// A state move, auto-start, automation retry, Graph Run, or a stage
    /// pipeline's later step. It always starts the Workflow chat.
    Workflow,
    /// Run item, Run now, the launch menu, or MCP. It starts the Workflow
    /// chat only when the ticket's workflow is not already held.
    Person,
}

impl RunRequester {
    /// The launch target kind a task run is prepared under. The launch
    /// intent carries who asked only through this kind.
    pub fn task_target_kind(self) -> &'static str {
        match self {
            Self::Workflow => "automation",
            Self::Person => "task",
        }
    }

    pub fn of_target_kind(target_kind: &str) -> Self {
        if target_kind == Self::Workflow.task_target_kind() {
            Self::Workflow
        } else {
            Self::Person
        }
    }

    /// Whether this start acts on the ticket's Workflow chat: it replaces or
    /// hands off from it. A person's start leaves every other run alone.
    pub fn acts_on_workflow_chat(self) -> bool {
        self == Self::Workflow
    }
}

/// Task runs that hold the Workflow chat role, live or ended. Callers add
/// their own ticket and host filters.
pub fn workflow_runs() -> Select<agent_run::Entity> {
    agent_run::Entity::find()
        .filter(agent_run::Column::Scope.eq("task"))
        .filter(agent_run::Column::WorkflowChat.eq(true))
}

/// Live Workflow chats. Callers add their own ticket filter.
pub fn live_workflow_runs() -> Select<agent_run::Entity> {
    workflow_runs().filter(agent_run::Column::EndedAt.is_null())
}

/// The ids of every Workflow chat, live or ended, for a subquery filter. A
/// session whose run has ended may still be awaiting cleanup.
pub fn workflow_run_ids() -> SelectStatement {
    workflow_runs()
        .select_only()
        .column(agent_run::Column::Id)
        .into_query()
}

/// Whether the ticket has a live Workflow chat on this Mac.
pub async fn has_live_workflow_run(
    database: &impl ConnectionTrait,
    issue_id: &str,
) -> Result<bool, DbErr> {
    Ok(live_workflow_runs()
        .filter(agent_run::Column::IssueId.is_in(super::work_item_id_forms(issue_id)))
        .one(database)
        .await?
        .is_some())
}

/// The role decision: whether a new run takes the Workflow chat role. The
/// IMMEDIATE preparation transaction serializes it with every other launch.
pub(super) async fn takes_workflow_role(
    transaction: &DatabaseTransaction,
    intent: &LaunchIntent,
) -> Result<bool, DbErr> {
    if intent.scope != "task" {
        return Ok(false);
    }
    if RunRequester::of_target_kind(&intent.target_kind) == RunRequester::Workflow {
        return Ok(true);
    }
    Ok(!ticket_workflow_is_held(transaction, &intent.issue_id, &intent.request_id).await?)
}

/// Whether something other than this request already holds the ticket's
/// workflow: a live Workflow chat here, one on another Board Mac, or a
/// running or held stage pipeline that this request did not start.
async fn ticket_workflow_is_held(
    database: &DatabaseTransaction,
    issue_id: &str,
    request_id: &str,
) -> Result<bool, DbErr> {
    if has_live_workflow_run(database, issue_id).await? {
        return Ok(true);
    }
    if crate::remote_workflow_mac(database, issue_id)
        .await?
        .is_some()
    {
        return Ok(true);
    }
    // Pipelines are an optional composed capability. Minimal Runs stores and
    // compositions without it have no pipeline table. This is schema
    // discovery only; its model read below still goes through SeaORM.
    let installed = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND name = ?",
            ["stage_pipeline_runs".into()],
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(false);
    }
    let pipelines = stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::IssueId.is_in(super::work_item_id_forms(issue_id)))
        .filter(stage_pipeline_run::Column::Status.is_in(["running", "held"]))
        .all(database)
        .await?;
    for pipeline in pipelines {
        // A pipeline is persisted before its first agent starts. That first
        // request owns the pipeline rather than adding work beside itself.
        // Run now uses decision_id; other callers use its idempotency key.
        let configuration: serde_json::Value = serde_json::from_str(&pipeline.launch_configuration)
            .map_err(|error| {
                DbErr::Custom(format!("invalid pipeline launch configuration: {error}"))
            })?;
        let own_kickoff = pipeline.decision_id == request_id
            || configuration["idempotency_key"].as_str() == Some(request_id);
        if !own_kickoff {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::RunRequester;

    #[test]
    fn the_target_kind_carries_who_asked_both_ways() {
        for requester in [RunRequester::Workflow, RunRequester::Person] {
            assert_eq!(
                RunRequester::of_target_kind(requester.task_target_kind()),
                requester
            );
        }
        assert!(RunRequester::Workflow.acts_on_workflow_chat());
        assert!(!RunRequester::Person.acts_on_workflow_chat());
    }
}

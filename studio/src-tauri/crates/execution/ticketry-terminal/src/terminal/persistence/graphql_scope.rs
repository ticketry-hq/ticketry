use sea_orm::{ColumnTrait, Condition, EntityTrait, QueryFilter, QuerySelect, QueryTrait};
use seaography::{
    async_graphql::dynamic::ResolverContext, GuardAction, LifecycleHooksInterface, OperationType,
};

use ticketry_entities::{
    agent_run, {issue, project}, {session, viewer_lease},
};

const TERMINAL_SESSIONS: &str = "AgentTerminalSessions";
const AGENT_RUNS: &str = "AgentRuns";
const VIEWER_LEASES: &str = "AgentRunViewerLeases";

pub struct TerminalReadScope;

impl LifecycleHooksInterface for TerminalReadScope {
    fn entity_guard(
        &self,
        _ctx: &ResolverContext,
        entity: &str,
        action: OperationType,
    ) -> GuardAction {
        if matches!(entity, TERMINAL_SESSIONS | AGENT_RUNS | VIEWER_LEASES)
            && action != OperationType::Read
        {
            return GuardAction::Block(Some("terminal generated mutations are private".to_owned()));
        }
        GuardAction::Allow
    }

    fn entity_filter(
        &self,
        _ctx: &ResolverContext,
        entity: &str,
        action: OperationType,
    ) -> Option<Condition> {
        if action != OperationType::Read {
            return None;
        }
        let namespace = crate::tmux_adapter::current_runtime_namespace().ok();
        match (entity, namespace) {
            (TERMINAL_SESSIONS, Some(namespace)) => Some(
                Condition::all()
                    .add(session::Column::RuntimeNamespace.eq(namespace))
                    .add(session::Column::ProjectId.in_subquery(authorized_project_ids())),
            ),
            (AGENT_RUNS, namespace) => Some(agent_run_scope(namespace)),
            (VIEWER_LEASES, Some(namespace)) => Some(
                Condition::all().add(
                    viewer_lease::Column::AgentRunId
                        .in_subquery(current_runtime_agent_run_ids(namespace)),
                ),
            ),
            (TERMINAL_SESSIONS, None) => {
                Some(Condition::all().add(session::Column::AgentRunId.is_null()))
            }
            (VIEWER_LEASES, None) => {
                Some(Condition::all().add(viewer_lease::Column::AgentRunId.is_null()))
            }
            _ => None,
        }
    }
}

/// An Agent Run is readable when its WorkItem is authorized and it either
/// has a terminal in this runtime namespace or lives on the chat host. A chat
/// run has no tmux session, so a missing namespace must not hide it; a
/// terminal run from another namespace stays hidden.
fn agent_run_scope(namespace: Option<String>) -> Condition {
    let chat_run = agent_run::Column::Host.eq(ticketry_runs::RunHostKind::T3_THREAD);
    let reachable = match namespace {
        Some(namespace) => Condition::any()
            .add(agent_run::Column::Id.in_subquery(current_runtime_agent_run_ids(namespace)))
            .add(chat_run),
        None => Condition::all().add(chat_run),
    };
    Condition::all()
        .add(agent_run::Column::IssueId.in_subquery(authorized_issue_ids()))
        .add(reachable)
}

fn authorized_project_ids() -> sea_orm::sea_query::SelectStatement {
    project::Entity::find()
        .select_only()
        .column(project::Column::Id)
        .into_query()
}

fn authorized_issue_ids() -> sea_orm::sea_query::SelectStatement {
    issue::Entity::find()
        .select_only()
        .column(issue::Column::Id)
        .filter(issue::Column::ProjectId.in_subquery(authorized_project_ids()))
        .into_query()
}

fn current_runtime_agent_run_ids(namespace: String) -> sea_orm::sea_query::SelectStatement {
    session::Entity::find()
        .select_only()
        .column(session::Column::AgentRunId)
        .filter(session::Column::RuntimeNamespace.eq(namespace))
        .into_query()
}

#[cfg(test)]
mod tests {
    use sea_orm::{DbBackend, EntityTrait, QueryFilter, QueryTrait};
    use ticketry_entities::agent_run;

    use super::agent_run_scope;

    fn sql(namespace: Option<String>) -> String {
        agent_run::Entity::find()
            .filter(agent_run_scope(namespace))
            .build(DbBackend::Sqlite)
            .to_string()
    }

    #[test]
    fn agent_run_scope_without_tmux_admits_only_authorized_chat_runs() {
        let without = sql(None);
        assert!(
            without.contains(r#""agent_runs"."host" = 't3_thread'"#),
            "{without}"
        );
        assert!(
            without.contains(r#""agent_runs"."issue_id" IN"#),
            "{without}"
        );
        assert!(!without.contains("agent_terminal_sessions"), "{without}");
        let with = sql(Some("runtime-1".to_owned()));
        assert!(with.contains("'runtime-1'"), "{with}");
        assert!(
            with.contains(r#"OR "agent_runs"."host" = 't3_thread'"#),
            "{with}"
        );
    }
}

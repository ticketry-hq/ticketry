//! End local runs on closed tickets or runs that were live when a durable
//! close occurrence committed, even if the ticket reopened between passes.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::{
    sea_query::Expr, ColumnTrait, DatabaseConnection, DbErr, EntityTrait, ExprTrait, QueryFilter,
    QuerySelect, QueryTrait,
};
use ticketry_entities::{agent_run, issue, launch_effect, session, state, transition_occurrence};
use ticketry_runs::{
    end_chat_run, normalize_timestamp, work_item_id_forms, EndOfLifeOrigin, RunHostKind,
    RunsPersistenceErrorCode, RunsServices,
};
use ticketry_terminal::{CleanupCause, TerminalCleanupService};
use ticketry_work_management::CLOSED_STATE_GROUPS;

pub(super) async fn end_runs(
    database: &DatabaseConnection,
    cleanup: &TerminalCleanupService,
) -> Vec<String> {
    let runs = match closing_runs(database).await {
        Ok(runs) => runs,
        Err(error) => return vec![format!("closed ticket runs: {error}")],
    };
    let mut failures = Vec::new();
    for run in runs {
        let result = if run.host == RunHostKind::T3_THREAD {
            // Record each end without waiting for the host. Its cleanup drain
            // delivers the stop even when the host is currently unavailable.
            end_chat_run(database, &run.id, EndOfLifeOrigin::WorkflowDecision, None)
                .await
                .map(drop)
                .map_err(|error| error.to_string())
        } else {
            end_terminal(database, cleanup, &run.id).await
        };
        if let Err(error) = result {
            failures.push(format!(
                "closed ticket {} run {}: {error}",
                run.issue_id, run.id
            ));
        }
    }
    failures
}

async fn closing_runs(
    database: &DatabaseConnection,
) -> Result<Vec<agent_run::Model>, sea_orm::DbErr> {
    let runs = agent_run::Entity::find()
        .filter(agent_run::Column::Scope.eq("task"))
        .filter(agent_run::Column::EndedAt.is_null())
        .all(database)
        .await?;
    if runs.is_empty() {
        return Ok(Vec::new());
    }
    let identities = runs
        .iter()
        .flat_map(|run| work_item_id_forms(&run.issue_id))
        .collect::<BTreeSet<_>>();
    let closed_states = state::Entity::find()
        .select_only()
        .column(state::Column::Id)
        .filter(state::Column::Group.is_in(CLOSED_STATE_GROUPS))
        .into_query();
    let closed_issues = issue::Entity::find()
        .select_only()
        .column(issue::Column::Id)
        .filter(issue::Column::Id.is_in(identities.iter().cloned()))
        .filter(issue::Column::StateId.in_subquery(closed_states))
        .into_tuple::<String>()
        .all(database)
        .await?
        .into_iter()
        .map(|id| work_item_id_forms(&id)[1].clone())
        .collect::<BTreeSet<_>>();
    let latest_close = transition_occurrence::Entity::find()
        .select_only()
        .column(transition_occurrence::Column::IssueId)
        .column_as(
            Expr::col(transition_occurrence::Column::CommittedAt).max(),
            "closed_at",
        )
        .filter(transition_occurrence::Column::IssueId.is_in(identities))
        .filter(transition_occurrence::Column::ToGroup.is_in(CLOSED_STATE_GROUPS))
        .group_by(transition_occurrence::Column::IssueId)
        .into_tuple::<(String, chrono::NaiveDateTime)>()
        .all(database)
        .await?
        .into_iter()
        .map(|(id, at)| (work_item_id_forms(&id)[1].clone(), at))
        .collect::<BTreeMap<_, _>>();
    let mut closing = Vec::new();
    for run in runs {
        let id = &work_item_id_forms(&run.issue_id)[1];
        if closed_issues.contains(id) {
            closing.push(run);
        } else if let Some(closed_at) = latest_close.get(id) {
            // Rust compares full-precision instants after the existing Runs
            // codec normalizes legacy naive timestamps and RFC3339 offsets.
            let normalized = normalize_timestamp(&run.started_at)
                .map_err(|error| DbErr::Custom(error.to_string()))?;
            let started_at = chrono::DateTime::parse_from_rfc3339(&normalized)
                .map_err(|error| DbErr::Custom(error.to_string()))?
                .naive_utc();
            if *closed_at >= started_at {
                closing.push(run);
            }
        }
    }
    Ok(closing)
}

async fn end_terminal(
    database: &DatabaseConnection,
    cleanup: &TerminalCleanupService,
    run_id: &str,
) -> Result<(), String> {
    if session::Entity::find_by_id(run_id)
        .one(database)
        .await
        .map_err(|error| error.to_string())?
        .is_some()
    {
        return cleanup
            .cleanup(run_id, CleanupCause::Explicit, "ticket-closed")
            .await
            .map(drop)
            .map_err(|error| error.to_string());
    }
    // A prepared terminal without a session can be settled before spawning.
    // Its current executor owns any leased launch, which the next pass sees
    // once it has a session or the executor returns the effect to prepared.
    let effect = launch_effect::Entity::find()
        .filter(launch_effect::Column::AgentRunId.eq(run_id))
        .filter(launch_effect::Column::State.eq("prepared"))
        .one(database)
        .await
        .map_err(|error| error.to_string())?;
    if let Some(effect) = effect {
        match RunsServices::new(database.clone())
            .effects()
            .fail_unstarted(
                &effect.effect_id,
                "ticket-closed",
                "ticket_closed",
                "The ticket is closed.",
                false,
            )
            .await
        {
            Ok(_) => {}
            Err(error) if error.code() == RunsPersistenceErrorCode::LaunchConflict => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "closed_tickets_tests.rs"]
mod tests;

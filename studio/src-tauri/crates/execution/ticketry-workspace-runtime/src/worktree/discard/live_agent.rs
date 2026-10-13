//! Discard cannot remove the checkout of an agent whose durable run is live.
use super::{error::WorktreeDiscardError, plan::DiscardPlan};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter,
    Statement,
};
use ticketry_entities::{agent_run, session};

pub(super) async fn check(
    database: &DatabaseConnection,
    plan: &DiscardPlan,
) -> Result<(), WorktreeDiscardError> {
    if !table_exists(database, "agent_runs").await? {
        return Ok(());
    }
    let runs = agent_run::Entity::find()
        .filter(agent_run::Column::EndedAt.is_null())
        .filter(agent_run::Column::Status.eq("running"))
        .filter(agent_run::Column::Cwd.is_not_null())
        .all(database)
        .await?;
    let checkout = plan
        .checkout
        .canonicalize()
        .unwrap_or_else(|_| plan.checkout.clone());
    let sessions_installed = table_exists(database, "agent_terminal_sessions").await?;
    for run in runs {
        let cwd = std::path::PathBuf::from(run.cwd.as_deref().unwrap_or_default());
        if cwd.canonicalize().unwrap_or(cwd) != checkout {
            continue;
        }
        if sessions_installed
            && session::Entity::find_by_id(&run.id)
                .one(database)
                .await?
                .is_some_and(|s| s.terminated_at.is_some())
        {
            continue;
        }
        return Err(WorktreeDiscardError::live_agent());
    }
    Ok(())
}

async fn table_exists(database: &DatabaseConnection, name: &str) -> Result<bool, sea_orm::DbErr> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",
            [name.into()],
        ))
        .await?
        .is_some())
}

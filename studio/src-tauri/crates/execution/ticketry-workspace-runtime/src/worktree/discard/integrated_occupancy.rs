//! Runs and retained terminals independently protect an integrated checkout.
use super::{error::WorktreeDiscardError, plan::DiscardPlan};
use sea_orm::{ColumnTrait, Condition, ConnectionTrait, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, session};

pub(crate) async fn occupied(
    database: &impl ConnectionTrait,
    plan: &DiscardPlan,
) -> Result<bool, WorktreeDiscardError> {
    let runs = agent_run::Entity::find()
        .filter(agent_run::Column::EndedAt.is_null())
        .all(database)
        .await?;
    for run in runs {
        if resolves(database, plan, run.cwd.as_deref(), &run.issue_id).await? {
            return Ok(true);
        }
    }
    let terminals = session::Entity::find()
        .filter(
            Condition::any()
                .add(session::Column::TerminatedAt.is_null())
                .add(session::Column::RuntimeCleanupPending.eq(true)),
        )
        .all(database)
        .await?;
    for terminal in terminals {
        let run = agent_run::Entity::find_by_id(&terminal.agent_run_id)
            .one(database)
            .await?;
        if resolves(
            database,
            plan,
            run.as_ref().and_then(|run| run.cwd.as_deref()),
            &terminal.task_id,
        )
        .await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn resolves(
    database: &impl ConnectionTrait,
    plan: &DiscardPlan,
    cwd: Option<&str>,
    task: &str,
) -> Result<bool, WorktreeDiscardError> {
    if let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) {
        let path = std::path::PathBuf::from(cwd);
        let checkout = plan
            .checkout
            .canonicalize()
            .unwrap_or_else(|_| plan.checkout.clone());
        return Ok(path.canonicalize().unwrap_or(path).starts_with(checkout));
    }
    if task == plan.top_level_row_id {
        return Ok(true);
    }
    // Missing launch cwd cannot prove that a descendant has released its owner.
    let owner = crate::worktree::status::owner::resolve(database, task).await?;
    Ok(owner.top_level_row_id() == plan.top_level_row_id)
}

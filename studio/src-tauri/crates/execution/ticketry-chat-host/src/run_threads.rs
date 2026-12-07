//! Which T3 thread hosts a chat run, and whether the run has ended, read
//! from the run row.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, EntityTrait, Statement};
use ticketry_entities::agent_run;
use ticketry_runs::RunHostKind;

/// The thread of `agent_run_id` when it is a chat run launched in
/// `environment_id`; `None` for a terminal run or another environment's run.
pub(crate) async fn thread_for_run(
    database: &DatabaseConnection,
    environment_id: &str,
    agent_run_id: &str,
) -> Option<String> {
    let run = agent_run::Entity::find_by_id(agent_run_id)
        .one(database)
        .await
        .ok()??;
    (run.host == RunHostKind::T3Thread.as_str()
        && run.t3_environment_id.as_deref() == Some(environment_id))
    .then_some(run.t3_thread_id)
    .flatten()
}

/// Whether the run has ended. A run that no longer exists counts as ended:
/// nothing may be sent for it.
pub(crate) async fn has_ended(
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<bool, DbErr> {
    Ok(agent_run::Entity::find_by_id(agent_run_id)
        .one(database)
        .await?
        .is_none_or(|run| run.ended_at.is_some()))
}

/// Whether the run's launch is still prepared or leased: not sent yet, or
/// being sent right now.
pub(crate) async fn launch_unsettled(
    database: &DatabaseConnection,
    agent_run_id: &str,
) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM runs_launch_effects
             WHERE agent_run_id = ? AND state IN ('prepared', 'leased')",
            [agent_run_id.into()],
        ))
        .await?
        .is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store;

    #[tokio::test]
    async fn a_chat_run_has_its_thread_and_a_terminal_run_has_none() {
        let (_dir, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "chat-run", "env-a", Some("thread-1")).await;
        test_store::insert_terminal_run(&database, "terminal-run").await;

        assert_eq!(
            thread_for_run(&database, "env-a", "chat-run")
                .await
                .as_deref(),
            Some("thread-1")
        );
        assert_eq!(thread_for_run(&database, "env-b", "chat-run").await, None);
        assert_eq!(
            thread_for_run(&database, "env-a", "terminal-run").await,
            None
        );
        assert_eq!(
            thread_for_run(&database, "env-a", "no-such-run").await,
            None
        );
    }
}

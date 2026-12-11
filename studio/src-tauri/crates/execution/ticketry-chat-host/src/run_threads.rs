//! Which T3 thread hosts a chat run, and whether the run has ended, read
//! from the run row.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, EntityTrait, Statement};
use ticketry_entities::agent_run;
use ticketry_runs::RunHostKind;

/// Which thread hosts a run, as one environment sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunThread {
    /// A chat run of this environment, with its thread.
    Thread(String),
    /// A terminal run, a run that no longer exists, or a chat run with no
    /// thread yet.
    NoThread,
    /// A chat run launched on another chat server's environment: this
    /// environment can neither read nor stop it.
    OtherEnvironment,
}

/// The thread of `agent_run_id` as `environment_id` sees it. A database
/// error is an error, never "no thread": cleanup must not confirm a run it
/// could not identify.
pub(crate) async fn thread_for_run(
    database: &DatabaseConnection,
    environment_id: &str,
    agent_run_id: &str,
) -> Result<RunThread, DbErr> {
    let Some(run) = agent_run::Entity::find_by_id(agent_run_id)
        .one(database)
        .await?
    else {
        return Ok(RunThread::NoThread);
    };
    if run.host != RunHostKind::T3Thread.as_str() {
        return Ok(RunThread::NoThread);
    }
    match (run.t3_environment_id.as_deref(), run.t3_thread_id) {
        (Some(environment), _) if environment != environment_id => Ok(RunThread::OtherEnvironment),
        (None, Some(_)) => Ok(RunThread::OtherEnvironment),
        (Some(_), Some(thread_id)) => Ok(RunThread::Thread(thread_id)),
        (_, None) => Ok(RunThread::NoThread),
    }
}

/// Whether the run belongs to another chat server's environment, so this
/// environment's recovery must leave it as it is. A read error is not proof
/// either way: the caller's own read reports it.
pub(crate) async fn on_other_environment(
    database: &DatabaseConnection,
    environment_id: &str,
    agent_run_id: &str,
) -> bool {
    matches!(
        thread_for_run(database, environment_id, agent_run_id).await,
        Ok(RunThread::OtherEnvironment)
    )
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
                .unwrap(),
            RunThread::Thread("thread-1".to_owned())
        );
        assert_eq!(
            thread_for_run(&database, "env-a", "terminal-run")
                .await
                .unwrap(),
            RunThread::NoThread
        );
        assert_eq!(
            thread_for_run(&database, "env-a", "no-such-run")
                .await
                .unwrap(),
            RunThread::NoThread
        );
    }

    #[tokio::test]
    async fn a_run_of_another_environment_is_named_as_such_and_an_error_stays_an_error() {
        let (_dir, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "chat-run", "env-a", Some("thread-1")).await;
        assert_eq!(
            thread_for_run(&database, "env-b", "chat-run")
                .await
                .unwrap(),
            RunThread::OtherEnvironment
        );
        database
            .execute_unprepared("PRAGMA foreign_keys = OFF; DROP TABLE agent_runs")
            .await
            .unwrap();
        assert!(
            thread_for_run(&database, "env-a", "chat-run")
                .await
                .is_err()
        );
    }
}

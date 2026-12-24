//! What Ticketry still owes its chat runs on one T3 environment: a launch,
//! follow-up or cleanup without a recorded answer, or a turn in progress.
//!
//! While anything is owed the built-in sidecar keeps running, and a resting
//! one is woken for it. A chat run that is merely open owes nothing: its
//! thread cannot change while T3 is stopped.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};

use crate::command_journal::CommandJournal;
use crate::run_threads::on_other_environment;
use crate::t3_watch_store::live_runs;

/// The states of an open run whose T3 thread waits for the person.
const SETTLED_TURNS: [&str; 4] = ["turn_complete", "error", "exited", "lost"];

/// Whether `environment_id` still owes work.
pub(crate) async fn owes_chat_work(
    database: &DatabaseConnection,
    environment_id: &str,
) -> Result<bool, DbErr> {
    let mut runs = CommandJournal::runs_with_pending_follow_ups(database).await?;
    runs.extend(unsettled_launches(database).await?);
    runs.extend(
        CommandJournal::pending_cleanups(database)
            .await?
            .into_iter()
            .map(|row| row.agent_run_id),
    );
    for run in runs {
        if !on_other_environment(database, environment_id, &run).await {
            return Ok(true);
        }
    }
    Ok(live_runs(database, environment_id)
        .await?
        .iter()
        .any(|run| {
            run.first_turn_pending
                || !run
                    .lifecycle_state
                    .as_deref()
                    .is_some_and(|state| SETTLED_TURNS.contains(&state))
        }))
}

async fn unsettled_launches(database: &DatabaseConnection) -> Result<Vec<String>, DbErr> {
    database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT agent_run_id FROM runs_launch_effects
             WHERE host = 't3_thread' AND state IN ('prepared', 'leased', 'cleanup_pending')",
        ))
        .await?
        .iter()
        .map(|row| row.try_get("", "agent_run_id"))
        .collect()
}

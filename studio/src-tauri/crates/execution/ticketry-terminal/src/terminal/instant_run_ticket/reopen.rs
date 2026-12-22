//! The reopen patch, bound to the installed chat host for closed chat runs.

use sea_orm::{DatabaseConnection, EntityTrait};
use seaography::async_graphql::{Context, Error, Result};
use ticketry_entities::agent_run;
use ticketry_launch::{RunHosts, RunReopenError};

use super::update::{chat_run, typed};

pub(super) async fn reopen_chat_run(
    context: &Context<'_>,
    database: &DatabaseConnection,
    id: &str,
) -> Result<agent_run::Model> {
    let run = chat_run(
        database,
        id,
        "agent_run_reopen_unsupported",
        "This run lives in a terminal and cannot be reopened as a chat.",
    )
    .await?;
    if run.closed_at.is_none() {
        return Ok(run);
    }
    let host = context
        .data::<RunHosts>()
        .ok()
        .and_then(|hosts| hosts.chat.ready_host().ok())
        .ok_or_else(|| failure(RunReopenError::HostUnavailable))?;
    host.reopen(id).await.map_err(failure)?;
    agent_run::Entity::find_by_id(id)
        .one(database)
        .await
        .map_err(|_| failure(RunReopenError::Failed))?
        .ok_or_else(|| typed("agent_run_not_found", "This run no longer exists."))
}

fn failure(error: RunReopenError) -> Error {
    match error {
        RunReopenError::HostUnavailable => typed(
            "agent_run_reopen_host_unavailable",
            "T3 Code cannot be reached. The chat stays closed. Try again when it is connected.",
        ),
        RunReopenError::ThreadGone => typed(
            "agent_run_reopen_thread_gone",
            "This chat's thread was archived or deleted in T3 Code, so it cannot be reopened.",
        ),
        RunReopenError::Refused { message } => typed("agent_run_reopen_refused", &message),
        RunReopenError::Failed => typed(
            "agent_run_reopen_failed",
            "Ticketry could not save the reopen. Try again.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_host_failure_has_its_stable_code_and_the_refusal_keeps_t3s_message() {
        for (error, code) in [
            (
                RunReopenError::HostUnavailable,
                "agent_run_reopen_host_unavailable",
            ),
            (RunReopenError::ThreadGone, "agent_run_reopen_thread_gone"),
            (RunReopenError::Failed, "agent_run_reopen_failed"),
            (
                RunReopenError::Refused {
                    message: "Fixture T3 refusal.".into(),
                },
                "agent_run_reopen_refused",
            ),
        ] {
            let error = failure(error);
            assert_eq!(
                error.extensions.unwrap().get("code").unwrap().to_string(),
                format!("\"{code}\"")
            );
            if code == "agent_run_reopen_refused" {
                assert_eq!(error.message, "Fixture T3 refusal.");
            }
        }
    }
}

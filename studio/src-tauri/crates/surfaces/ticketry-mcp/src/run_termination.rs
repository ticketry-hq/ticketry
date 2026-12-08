//! `terminate_current_run`: the run named by the authenticated principal
//! ends, whichever host it lives in.
//!
//! A terminal run keeps its established path (session row, tmux cleanup). A
//! chat run (`host = 't3_thread'`) ends through `end_chat_run` and, after the
//! same response grace, the chat host's `end_and_confirm`. With no host
//! installed or a host that is not Ready, the cleanup row stays pending for
//! the chat host's watcher; the reply is still `ok` because the end is
//! recorded. Either way a repeated call answers `already_terminated`.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, Statement};
use serde_json::{json, Value};

use ticketry_entities::session;
use ticketry_launch::ChatHostSlot;
use ticketry_runs::{end_chat_run, EndOfLifeOrigin};
use ticketry_terminal::{
    AuthenticatedAgentRun, TerminalCleanupError, TerminalCleanupErrorCode, TerminalCleanupService,
};

use super::termination_eligibility;
use super::tool_surface::{TypedTool, TypedTools};
use super::RunPrincipal;

const RESPONSE_GRACE: std::time::Duration = std::time::Duration::from_millis(250);
const CHAT_HOST: &str = "t3_thread";

pub(super) fn typed_tools() -> TypedTools {
    TypedTools::default().with(
        TypedTool::without_parameters(
            "terminate_current_run",
            "Terminate only the Studio run bound to this MCP request. This stops the run without changing or archiving its ticket. A committed handoff keeps the run alive and returns \"continued_by_handoff\" so its queued destination prompt can run.",
            |call| async move {
                Ok(terminate_current_run(
                    &call.database,
                    &call.terminal_cleanup,
                    &call.chat_host,
                    &call.principal,
                )
                .await)
            },
        )
        .run_only(),
    )
}

/// Terminate only the run named by the authenticated MCP principal. The tool
/// accepts no target argument, so no caller can widen the blast radius.
async fn terminate_current_run(
    database: &DatabaseConnection,
    service: &TerminalCleanupService,
    chat_host: &ChatHostSlot,
    principal: &RunPrincipal,
) -> Value {
    match run_host(database, &principal.agent_run_id).await {
        Ok(Some(host)) if host == CHAT_HOST => {
            terminate_chat_run(database, chat_host, principal).await
        }
        // A terminal run, an unknown run, or a store without the host column
        // keeps the established path and its error vocabulary.
        _ => terminate_terminal_run(service, principal).await,
    }
}

/// The run's host; `None` for an unknown run, which the terminal path
/// answers with its established code.
async fn run_host(database: &DatabaseConnection, agent_run_id: &str) -> Result<Option<String>, ()> {
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT host FROM agent_runs WHERE id = ?",
            [agent_run_id.into()],
        ))
        .await
        .map_err(|_| ())?
        .map(|row| row.try_get::<String>("", "host").map_err(|_| ()))
        .transpose()
}

async fn run_ended(database: &DatabaseConnection, agent_run_id: &str) -> Result<bool, ()> {
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT ended_at IS NOT NULL AS ended FROM agent_runs WHERE id = ?",
            [agent_run_id.into()],
        ))
        .await
        .map_err(|_| ())?
        .ok_or(())?
        .try_get::<bool>("", "ended")
        .map_err(|_| ())
}

/// A chat run: `already_terminated` means the run has ended. Otherwise the
/// handoff check, then one end, then the host's cleanup after the grace.
async fn terminate_chat_run(
    database: &DatabaseConnection,
    chat_host: &ChatHostSlot,
    principal: &RunPrincipal,
) -> Value {
    let agent_run_id = principal.agent_run_id.clone();
    let Ok(already_terminated) = run_ended(database, &agent_run_id).await else {
        return json!({"ok": false, "error": "terminate_failed"});
    };
    if !already_terminated {
        if let Some(rejection) = termination_eligibility::rejection(database, principal).await {
            return rejection;
        }
        match end_chat_run(
            database,
            &agent_run_id,
            EndOfLifeOrigin::AgentSelfTermination,
            None,
        )
        .await
        {
            Ok(ended) if !ended.already_ended => confirm_after_grace(chat_host, &agent_run_id),
            Ok(_) => {}
            Err(error) => {
                eprintln!(
                    "Ticketry could not end chat run {agent_run_id} for self-termination: {error}"
                );
                return json!({"ok": false, "error": "terminate_failed"});
            }
        }
    }
    json!({
        "ok": true,
        "termination_requested": true,
        "terminated": true,
        "already_terminated": already_terminated,
        "agent_run_id": agent_run_id,
    })
}

/// After the response grace, asks a Ready chat host to stop the thread's work
/// and confirm. Without one the cleanup row waits for the watcher, and the
/// log says which: no host in this slot (a composition fault) or a host that
/// is not Ready.
fn confirm_after_grace(chat_host: &ChatHostSlot, agent_run_id: &str) {
    let chat_host = chat_host.clone();
    let agent_run_id = agent_run_id.to_owned();
    tokio::spawn(async move {
        tokio::time::sleep(RESPONSE_GRACE).await;
        let Ok(host) = chat_host.ready_host() else {
            eprintln!(
                "{}",
                unconfirmed_cleanup_notice(&agent_run_id, chat_host.host().is_some())
            );
            return;
        };
        if let Err(error) = host.end_and_confirm(&agent_run_id).await {
            eprintln!("Ticketry could not confirm the chat cleanup of {agent_run_id}: {error}");
        }
    });
}

/// The log line for a chat end whose cleanup the chat host did not confirm.
fn unconfirmed_cleanup_notice(agent_run_id: &str, host_installed: bool) -> String {
    if host_installed {
        format!(
            "Ticketry ended chat run {agent_run_id}; the chat host is not Ready, so its watcher will clean up the thread"
        )
    } else {
        format!(
            "Ticketry ended chat run {agent_run_id}, but this MCP service holds no chat host; the thread is cleaned up only by the chat host's watcher"
        )
    }
}

async fn terminate_terminal_run(
    service: &TerminalCleanupService,
    principal: &RunPrincipal,
) -> Value {
    let already_terminated = session::Entity::find_by_id(&principal.agent_run_id)
        .one(service.database())
        .await
        .ok()
        .flatten()
        .is_some_and(|terminal| terminal.terminated_at.is_some());
    if !already_terminated {
        if let Some(rejection) =
            termination_eligibility::rejection(service.database(), principal).await
        {
            return rejection;
        }
    }
    let authenticated = AuthenticatedAgentRun {
        agent_run_id: principal.agent_run_id.clone(),
        issue_id: principal.issue_id.clone(),
        project_id: principal.project_id.clone(),
        scope: principal.scope.clone(),
    };
    let request_id = format!("mcp-self:{}", principal.agent_run_id);
    match service
        .request_current_run_termination(&authenticated, &request_id)
        .await
    {
        Ok(terminal) => {
            if !already_terminated {
                let service = service.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(RESPONSE_GRACE).await;
                    if let Err(error) = service
                        .terminate_current_run(&authenticated, &request_id)
                        .await
                    {
                        eprintln!(
                            "Ticketry could not complete requested self-termination for {}: {}",
                            authenticated.agent_run_id, error
                        );
                    }
                });
            }
            json!({
                "ok": true,
                "termination_requested": true,
                "terminated": terminal.terminated_at.is_some(),
                "already_terminated": already_terminated,
                "agent_run_id": terminal.agent_run_id,
            })
        }
        Err(error) => json!({"ok": false, "error": compatibility_code(&error)}),
    }
}

/// Preserve the established run-control error vocabulary so historical agents
/// keep reading the same codes after Rust took authority.
fn compatibility_code(error: &TerminalCleanupError) -> &'static str {
    match error.code() {
        TerminalCleanupErrorCode::NotFound => "caller_run_unknown",
        TerminalCleanupErrorCode::InvalidRequest => "caller_run_unbound",
        TerminalCleanupErrorCode::CleanupPending | TerminalCleanupErrorCode::RuntimeUnavailable => {
            "terminate_failed"
        }
        _ => error.code_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unconfirmed_chat_cleanup_names_why() {
        assert!(unconfirmed_cleanup_notice("run-1", false).contains("holds no chat host"));
        assert!(unconfirmed_cleanup_notice("run-1", true).contains("not Ready"));
    }

    #[test]
    fn termination_errors_keep_the_established_run_control_codes() {
        assert_eq!(
            compatibility_code(&TerminalCleanupError::new(
                TerminalCleanupErrorCode::NotFound,
                "missing"
            )),
            "caller_run_unknown"
        );
        assert_eq!(
            compatibility_code(&TerminalCleanupError::new(
                TerminalCleanupErrorCode::InvalidRequest,
                "mismatched"
            )),
            "caller_run_unbound"
        );
        assert_eq!(
            compatibility_code(&TerminalCleanupError::new(
                TerminalCleanupErrorCode::CleanupPending,
                "down"
            )),
            "terminate_failed"
        );
    }
}

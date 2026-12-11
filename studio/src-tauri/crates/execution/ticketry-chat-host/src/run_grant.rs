//! The run-scoped credential a ticket run's MCP server carries, minted inside
//! the chat host from authority the desktop injects.
//!
//! [`TicketRunAuthority`] holds the MCP runtime's own [`RunAuthority`] (a
//! clone sharing the grant map the listener authenticates against), the
//! operations a provider run may call, and the hook runner and data
//! directory the server command is built from. A [`RunGrant`] lives only in
//! memory: it is never journaled or logged, its `Debug` is redacted and its
//! buffer is wiped on drop. A crash loses it; recovery issues a new one.

use std::path::PathBuf;

use ticketry_launch::{mcp_server_spec, McpServerSpec, RunHostError};
use ticketry_runs::{AuthorizationFailure, RunAuthority};

use crate::secret::BearerToken;

/// What the chat host needs to give a ticket run its own Ticketry tools.
#[derive(Clone)]
pub struct TicketRunAuthority {
    /// The MCP runtime's authority, never a startup placeholder: grants the
    /// listener does not know would never authenticate.
    pub run_authority: RunAuthority,
    /// The operations a provider run may call.
    pub operations: Vec<String>,
    pub hook_runner: PathBuf,
    /// The data directory the MCP listener serves.
    pub data_directory: PathBuf,
}

impl std::fmt::Debug for TicketRunAuthority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TicketRunAuthority")
            .field("operations", &self.operations.len())
            .finish_non_exhaustive()
    }
}

impl TicketRunAuthority {
    /// The run's stdio server command, the terminal's own (`ticketry-hook mcp`).
    pub(crate) fn server_spec(&self, agent_run_id: &str) -> McpServerSpec {
        mcp_server_spec(&self.hook_runner, &self.data_directory, agent_run_id)
    }
}

/// One run's credential, as the `authorization` value the hook presents.
pub(crate) struct RunGrant(BearerToken);

impl RunGrant {
    /// The secret, for the server's sensitive environment entry only.
    pub(crate) fn expose_for_environment(&self) -> &str {
        self.0.expose_for_header()
    }
}

impl std::fmt::Debug for RunGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RunGrant(<redacted>)")
    }
}

/// Issues a grant for an active run. Only a run the authority finds ended
/// or unknown is `Rejected`; any other failure (its run read or its grant
/// store failed) is `Pending`, with the authority's code, for a later pass.
pub(crate) async fn issue_grant(
    authority: &TicketRunAuthority,
    agent_run_id: &str,
) -> Result<RunGrant, RunHostError> {
    authority
        .run_authority
        .issue(agent_run_id, authority.operations.iter().cloned())
        .await
        .map(|value| RunGrant(BearerToken::new(value)))
        .map_err(|failure| grant_error(&failure))
}

/// Issue the grant for a staged Move continuation. Its MCP principal is
/// activated by the run authority only after the continuation is published.
pub(crate) async fn issue_prepared_board_grant(
    authority: &TicketRunAuthority,
    agent_run_id: &str,
) -> Result<RunGrant, RunHostError> {
    authority
        .run_authority
        .issue_for_prepared_board_move(agent_run_id, authority.operations.clone())
        .await
        .map(|value| RunGrant(BearerToken::new(value)))
        .map_err(|failure| grant_error(&failure))
}

fn grant_error(failure: &AuthorizationFailure) -> RunHostError {
    let field = |name: &str| failure.0[name].as_str().unwrap_or_default().to_owned();
    let (error, reason) = (field("error"), field("reason"));
    match error.as_str() {
        "caller_run_unbound" | "caller_run_unknown" => RunHostError::Rejected {
            message: format!("The run cannot be given Ticketry tools: {reason}."),
        },
        _ => RunHostError::Pending {
            message: format!("The run's Ticketry tools could not be issued: {error} ({reason})."),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store;
    use sea_orm::ConnectionTrait;

    fn authority(database: sea_orm::DatabaseConnection) -> TicketRunAuthority {
        TicketRunAuthority {
            run_authority: RunAuthority::new(database),
            operations: vec!["get_work_item".into()],
            hook_runner: "/opt/ticketry/ticketry-hook".into(),
            data_directory: "/data".into(),
        }
    }

    /// The listener's own check is the app tier's test (the minimal store
    /// here has no Work Items to resolve a principal against).
    #[tokio::test]
    async fn an_active_run_gets_a_bearer_grant_that_never_prints() {
        let (_directory, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "run-1", "env", None).await;
        let authority = authority(database);
        let grant = issue_grant(&authority, "run-1").await.unwrap();
        let value = grant.expose_for_environment();
        assert!(value.starts_with("Bearer ") && value.len() > 40);
        assert_eq!(format!("{grant:?}"), "RunGrant(<redacted>)");
        assert!(!format!("{authority:?}").contains("ticketry-hook"));
    }

    #[tokio::test]
    async fn an_ended_run_is_refused() {
        let (_directory, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "run-1", "env", None).await;
        database
            .execute_unprepared("UPDATE agent_runs SET ended_at = '2026-12-07T00:00:00Z'")
            .await
            .unwrap();
        let refused = issue_grant(&authority(database), "run-1")
            .await
            .unwrap_err();
        assert!(matches!(refused, RunHostError::Rejected { .. }));
    }

    #[test]
    fn only_an_ended_or_unknown_run_is_refused() {
        let failure = |error: &str, reason: &str| {
            grant_error(&AuthorizationFailure(
                serde_json::json!({"ok": false, "error": error, "reason": reason}),
            ))
        };
        for (error, reason) in [
            ("caller_run_unbound", "caller_run_inactive"),
            ("caller_run_unknown", "caller_run_unknown"),
        ] {
            assert!(matches!(
                failure(error, reason),
                RunHostError::Rejected { .. }
            ));
        }
        for reason in [
            "authorization_unavailable",
            "authorization_persistence_failed",
        ] {
            let pending = failure("run_control_unavailable", reason);
            assert!(
                matches!(&pending, RunHostError::Pending { message } if message.contains(reason))
            );
        }
    }

    #[test]
    fn the_server_command_is_the_terminal_hook() {
        let spec = authority_spec();
        assert_eq!(spec.command, "/opt/ticketry/ticketry-hook");
        assert_eq!(
            spec.args,
            ["mcp", "--data-dir", "/data", "--agent-run-id", "run-9"]
        );
    }

    fn authority_spec() -> McpServerSpec {
        mcp_server_spec(
            std::path::Path::new("/opt/ticketry/ticketry-hook"),
            std::path::Path::new("/data"),
            "run-9",
        )
    }
}

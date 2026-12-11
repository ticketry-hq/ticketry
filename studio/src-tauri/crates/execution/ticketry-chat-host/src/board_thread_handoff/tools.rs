//! Attach the destination run's MCP authority to an already imported thread.

use sea_orm::{
    ConnectionTrait, EntityTrait, SqliteTransactionMode, TransactionOptions, TransactionTrait,
};
use serde_json::{json, Value};
use ticketry_entities::agent_run;
use ticketry_launch::RunHostError;
use ticketry_runs::RunHostKind;
use uuid::Uuid;

use super::{read_thread, valid_project_id, BoardThreadTransfer, ProjectedThread};
use crate::{
    host_access::HostAccess,
    launch_send::{pending, storage},
    orchestration_commands::DISPATCH_COMMAND,
    remote_chat_view::{valid_environment_id, valid_thread_id},
    run_grant::issue_prepared_board_grant,
    run_servers::{allocate_in, register, server_for_run},
    ChatEndpoint, ChatRunHost,
};

impl ChatRunHost {
    /// Bind the existing local continuation and its run-scoped tools to the
    /// exact imported thread. The owning run service prepares the continuation
    /// before this call and publishes it only after this readback succeeds.
    pub async fn attach_board_thread_tools(
        &self,
        continuation_run_id: &str,
        issue_id: &str,
        transfer: &BoardThreadTransfer,
        project_id: &str,
        command_id: Uuid,
    ) -> Result<(), RunHostError> {
        if !matches!(self.access, HostAccess::Attached(_))
            || issue_id.is_empty()
            || command_id.is_nil()
            || !valid_environment_id(&transfer.destination_environment_id)
            || !valid_thread_id(&transfer.destination_thread_id)
            || !valid_project_id(project_id)
        {
            return Err(invalid_binding());
        }
        let authority = self
            .ticket_authority
            .as_ref()
            .ok_or(RunHostError::Unavailable)?;
        let endpoint = self.checked_endpoint().await?;
        if endpoint.environment_id() != transfer.destination_environment_id
            || endpoint.loopback_http_port().is_none()
        {
            return Err(invalid_binding());
        }
        require_bound_run(&self.database, continuation_run_id, issue_id, transfer).await?;
        let rpc = self
            .access
            .open_connection(&endpoint)
            .await
            .map_err(pending)?;
        let initial = read_thread(&rpc, &transfer.destination_thread_id)
            .await
            .map_err(pending)?;
        require_project(&initial, project_id)?;
        let server = self
            .board_server(continuation_run_id, issue_id, transfer)
            .await?;

        let settings = self
            .access
            .settings_connection(&endpoint)
            .await
            .map_err(pending)?;
        let registered = async {
            let grant = issue_prepared_board_grant(authority, continuation_run_id).await?;
            register(
                &settings.connection,
                &self.database,
                &server,
                &authority.server_spec(continuation_run_id),
                &grant,
            )
            .await
        }
        .await;
        settings.close().await;
        registered?;

        require_bound_run(&self.database, continuation_run_id, issue_id, transfer).await?;
        let current = read_thread(&rpc, &transfer.destination_thread_id)
            .await
            .map_err(pending)?;
        require_project(&current, project_id)?;
        if has_server(&current, &server) {
            return Ok(());
        }
        let overrides = enable_server(current.tool_overrides, &server)?;
        // T3 applies this ID once. Read back rather than trusting a reply:
        // a dropped response may already have installed the override.
        let _ = rpc
            .call(
                DISPATCH_COMMAND,
                json!({
                    "type": "thread.tool-overrides.set",
                    "commandId": command_id.to_string(),
                    "threadId": transfer.destination_thread_id,
                    "toolOverrides": overrides,
                }),
            )
            .await;
        let observed = read_thread(&rpc, &transfer.destination_thread_id)
            .await
            .map_err(pending)?;
        require_project(&observed, project_id)?;
        require_bound_run(&self.database, continuation_run_id, issue_id, transfer).await?;
        if !has_server(&observed, &server) {
            return Err(pending(
                "the moved chat's Ticketry tools could not be verified",
            ));
        }
        Ok(())
    }

    async fn board_server(
        &self,
        run_id: &str,
        issue_id: &str,
        transfer: &BoardThreadTransfer,
    ) -> Result<String, RunHostError> {
        let tx = self
            .database
            .begin_with_options(TransactionOptions {
                sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
                ..Default::default()
            })
            .await
            .map_err(storage)?;
        require_bound_run(&tx, run_id, issue_id, transfer).await?;
        let name = match server_for_run(&tx, run_id).await.map_err(storage)? {
            Some(name) if self.names.scheme().sequence_of(&name).is_some() => name,
            Some(_) => return Err(invalid_binding()),
            None => {
                allocate_in(&tx, run_id, &self.names)
                    .await
                    .map_err(pending)?
                    .name
            }
        };
        tx.commit().await.map_err(storage)?;
        Ok(name)
    }
}

async fn require_bound_run(
    database: &impl ConnectionTrait,
    run_id: &str,
    issue_id: &str,
    transfer: &BoardThreadTransfer,
) -> Result<(), RunHostError> {
    let bound = agent_run::Entity::find_by_id(run_id)
        .one(database)
        .await
        .map_err(storage)?
        .is_some_and(|run| {
            run.host == RunHostKind::T3Thread.as_str()
                && run.scope == "board_move_pending"
                && run.status == "board_move_prepared"
                && ticketry_runs::work_item_id_forms(issue_id).contains(&run.issue_id)
                && run.ended_at.is_some()
                && run.closed_at.is_some()
                && run.t3_environment_id.as_deref()
                    == Some(transfer.destination_environment_id.as_str())
                && run.t3_thread_id.as_deref() == Some(transfer.destination_thread_id.as_str())
        });
    if !bound {
        return Err(invalid_binding());
    }
    Ok(())
}

fn invalid_binding() -> RunHostError {
    RunHostError::Rejected {
        message: "The prepared continuation does not own this destination T3 Code chat.".into(),
    }
}

fn require_project(thread: &ProjectedThread, project_id: &str) -> Result<(), RunHostError> {
    if thread.project_id.as_deref() != Some(project_id)
        || thread.archived_at.is_some()
        || thread.deleted_at.is_some()
    {
        return Err(invalid_binding());
    }
    Ok(())
}

fn has_server(thread: &ProjectedThread, server: &str) -> bool {
    thread
        .tool_overrides
        .as_ref()
        .and_then(|value| value.get("mcpServers"))
        .and_then(|value| value.get(server))
        .and_then(Value::as_bool)
        == Some(true)
}

fn enable_server(overrides: Option<Value>, server: &str) -> Result<Value, RunHostError> {
    let mut overrides = overrides.unwrap_or_else(|| json!({}));
    let root = overrides
        .as_object_mut()
        .ok_or_else(|| pending("T3 Code returned unreadable tool overrides"))?;
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| pending("T3 Code returned unreadable MCP overrides"))?;
    servers.insert(server.to_owned(), Value::Bool(true));
    Ok(overrides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_run_scoped_tools_without_replacing_other_thread_preferences() {
        let before = json!({"mcpServers": {"existing": false}, "skills": {"team:code": true}});
        assert_eq!(
            enable_server(Some(before), "tk0010r7").unwrap(),
            json!({"mcpServers": {"existing": false, "tk0010r7": true}, "skills": {"team:code": true}})
        );
        assert!(enable_server(Some(json!({"mcpServers": true})), "tk0010r7").is_err());
    }
}

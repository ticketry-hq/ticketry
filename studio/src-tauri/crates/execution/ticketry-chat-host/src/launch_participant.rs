//! The chat host's part of the launch transaction.
//!
//! On a launch's first preparation it mints the thread, command and message
//! ids and writes them, with the host's environment, to the run row and the
//! command journal, all in the caller's transaction: a crash after commit and
//! before the send leaves every id durable for recovery. A reused preparation
//! (the same client request again) writes and mints nothing.
//!
//! A ticket launch (scope `task`) also allocates the run's server name and
//! journals two steps instead of one: `thread.create` (step 1) and the first
//! `message.dispatch` (step 2). Their payloads are saved by the sender just
//! before its first T3 call, since title, branch and reasoning are not known
//! here; a pending create with no payload was never sent.

use async_trait::async_trait;
use sea_orm::{sea_query::Expr, ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, launch_material};
use ticketry_runs::{
    LaunchIntent, LaunchPreparationParticipant, RunHostKind, RunsPersistenceError,
    RunsPersistenceErrorCode,
};

use std::sync::Arc;

use crate::chat_endpoint::ChatEndpoint;
use crate::command_journal::{digest, CommandJournal, CommandKind, JournaledCommand};
use crate::host_access::HostAccess;
use crate::run_servers::{allocate_in, NamesReconciled};

pub(crate) const TICKET_SCOPE: &str = "task";

pub(crate) struct ChatLaunchParticipant {
    pub(crate) access: HostAccess,
    pub(crate) names: Arc<NamesReconciled>,
}

/// What the launch command is built from; its digest is journaled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaunchInputs {
    pub(crate) prompt: String,
    pub(crate) folder: String,
    pub(crate) provider: String,
    pub(crate) model: Option<String>,
}

impl LaunchInputs {
    pub(crate) fn digest(&self) -> String {
        digest(&[
            &self.prompt,
            &self.folder,
            &self.provider,
            self.model.as_deref().unwrap_or(""),
        ])
    }

    /// A ticket launch's digest: the inputs, the scope and the server name.
    pub(crate) fn ticket_digest(&self, scope: &str, server: &str) -> String {
        digest(&[
            &self.prompt,
            &self.folder,
            &self.provider,
            self.model.as_deref().unwrap_or(""),
            scope,
            server,
        ])
    }
}

fn failure(code: RunsPersistenceErrorCode, message: &str) -> RunsPersistenceError {
    RunsPersistenceError::new(code, message.to_owned())
}

fn storage(error: sea_orm::DbErr) -> RunsPersistenceError {
    failure(RunsPersistenceErrorCode::Storage, &error.to_string())
}

/// Reads a chat launch's inputs from its run row and launch material.
pub(crate) async fn launch_inputs<C: sea_orm::ConnectionTrait>(
    connection: &C,
    agent_run_id: &str,
) -> Result<LaunchInputs, RunsPersistenceError> {
    let invalid = |message| failure(RunsPersistenceErrorCode::InvalidLaunchIntent, message);
    let run = agent_run::Entity::find_by_id(agent_run_id)
        .one(connection)
        .await
        .map_err(storage)?
        .ok_or_else(|| invalid("The chat launch has no Agent Run."))?;
    let material = launch_material::Entity::find()
        .filter(launch_material::Column::AgentRunId.eq(agent_run_id))
        .one(connection)
        .await
        .map_err(storage)?
        .ok_or_else(|| invalid("The chat launch has no launch material."))?;
    Ok(LaunchInputs {
        prompt: material
            .prompt
            .filter(|prompt| !prompt.trim().is_empty())
            .ok_or_else(|| invalid("A chat launch needs a first prompt."))?,
        folder: run
            .cwd
            .filter(|folder| !folder.is_empty())
            .ok_or_else(|| invalid("A chat launch needs a resolved folder."))?,
        provider: material
            .provider
            .ok_or_else(|| invalid("A chat launch needs a provider."))?,
        model: material.model,
    })
}

/// Fresh T3 ids for one launch.
pub(crate) fn mint_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4())
}

#[async_trait]
impl LaunchPreparationParticipant for ChatLaunchParticipant {
    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        if reused {
            return Ok(());
        }
        if intent.host != RunHostKind::T3Thread {
            return Err(failure(
                RunsPersistenceErrorCode::InvalidLaunchIntent,
                "The chat host prepares only chat launches.",
            ));
        }
        let endpoint = self.access.endpoint().ok_or_else(|| {
            failure(
                RunsPersistenceErrorCode::Storage,
                "Chat host is not running",
            )
        })?;
        let inputs = launch_inputs(transaction, &intent.agent_run_id).await?;
        let thread_id = uuid::Uuid::new_v4().to_string();
        let changed = agent_run::Entity::update_many()
            .col_expr(
                agent_run::Column::T3EnvironmentId,
                Expr::value(endpoint.environment_id().to_owned()),
            )
            .col_expr(
                agent_run::Column::T3ThreadId,
                Expr::value(thread_id.clone()),
            )
            .filter(agent_run::Column::Id.eq(&intent.agent_run_id))
            .filter(agent_run::Column::T3ThreadId.is_null())
            .exec(transaction)
            .await
            .map_err(storage)?
            .rows_affected;
        if changed != 1 {
            return Err(failure(
                RunsPersistenceErrorCode::LaunchConflict,
                "The chat run already names a thread.",
            ));
        }
        if intent.scope == TICKET_SCOPE {
            return journal_ticket_steps(transaction, intent, &inputs, thread_id, &self.names)
                .await;
        }
        CommandJournal::record_in(
            transaction,
            &JournaledCommand {
                command_id: mint_id("ticketry-launch"),
                agent_run_id: intent.agent_run_id.clone(),
                kind: CommandKind::LaunchThread,
                thread_id,
                message_id: Some(mint_id("ticketry-message")),
                payload_digest: inputs.digest(),
                payload: None,
                state: "pending".to_owned(),
                launch_step: 0,
            },
        )
        .await
        .map_err(storage)
    }
}

/// Allocates the run's server and journals the create and first message.
async fn journal_ticket_steps(
    transaction: &DatabaseTransaction,
    intent: &LaunchIntent,
    inputs: &LaunchInputs,
    thread_id: String,
    names: &NamesReconciled,
) -> Result<(), RunsPersistenceError> {
    let server = allocate_in(transaction, &intent.agent_run_id, names).await?;
    let payload_digest = inputs.ticket_digest(&intent.scope, &server.name);
    let steps = [
        (CommandKind::LaunchThread, "ticketry-create", None, 1),
        (
            CommandKind::DispatchMessage,
            "ticketry-first-message",
            Some(mint_id("ticketry-message")),
            2,
        ),
    ];
    for (kind, prefix, message_id, launch_step) in steps {
        CommandJournal::record_in(
            transaction,
            &JournaledCommand {
                command_id: mint_id(prefix),
                agent_run_id: intent.agent_run_id.clone(),
                kind,
                thread_id: thread_id.clone(),
                message_id,
                payload_digest: payload_digest.clone(),
                payload: None,
                state: "pending".to_owned(),
                launch_step,
            },
        )
        .await
        .map_err(storage)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "launch_participant_tests.rs"]
mod tests;

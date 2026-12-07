//! The chat host's part of the launch transaction.
//!
//! On a launch's first preparation it mints the thread, command and message
//! ids and writes them, with the host's environment, to the run row and the
//! command journal, all in the caller's transaction: a crash after commit and
//! before the send leaves every id durable for recovery. A reused preparation
//! (the same client request again) writes and mints nothing.

use async_trait::async_trait;
use sea_orm::{sea_query::Expr, ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, launch_material};
use ticketry_runs::{
    LaunchIntent, LaunchPreparationParticipant, RunHostKind, RunsPersistenceError,
    RunsPersistenceErrorCode,
};

use crate::chat_endpoint::ChatEndpoint;
use crate::command_journal::{digest, CommandJournal, CommandKind, JournaledCommand};
use crate::host_access::HostAccess;

pub(crate) struct ChatLaunchParticipant {
    pub(crate) access: HostAccess,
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
            },
        )
        .await
        .map_err(storage)
    }
}

#[cfg(test)]
#[path = "launch_participant_tests.rs"]
mod tests;

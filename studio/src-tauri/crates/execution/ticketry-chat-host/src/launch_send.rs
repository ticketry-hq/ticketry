//! Sending one prepared, leased chat launch with its journaled ids, and
//! settling what T3 answered.
//!
//! A Conversation sends only `launchThread` (Phase 2 D-13); a ticket run's
//! two-step `thread.create` path is `ticket_launch`. An answer settles the launch; a refusal fails it and leaves its
//! command rejected for good; no answer leaves the command pending and the
//! effect leased, so recovery resolves it after the lease expires. A run
//! ended before the send is never launched.

use sea_orm::EntityTrait;
use serde_json::Value;
use ticketry_entities::agent_run;
use ticketry_launch::RunHostError;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::chat_name::{generates_name, UNNAMED_CHAT};
use crate::command_journal::{CommandJournal, JournaledCommand};
use crate::launch_participant::{launch_inputs, LaunchInputs};
use crate::launch_service::ChatRunHost;
use crate::launch_settlement::{settle_failed, settle_started, withdraw_ended};
use crate::model_selection::{default_model, provider_instance};
use crate::orchestration_commands::{launch_thread, LaunchThread, RuntimeMode};
use crate::provider_account::{account_for, AccountError};
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_interrupt::{interrupt_active_runs, Interrupted};
use crate::run_threads::has_ended;
use crate::t3_project::{ensure_project, ProjectError};
use crate::thread_projection::{read_projection, ProjectionRead, ThreadProjection};

pub(crate) fn storage(error: impl std::fmt::Display) -> RunHostError {
    RunHostError::Storage {
        message: error.to_string(),
    }
}

pub(crate) fn pending(error: impl std::fmt::Display) -> RunHostError {
    RunHostError::Pending {
        message: error.to_string(),
    }
}

/// The journaled launch command of a run, with the inputs it was built from.
pub(crate) struct JournaledLaunch {
    pub(crate) command: JournaledCommand,
    pub(crate) inputs: LaunchInputs,
}

impl ChatRunHost {
    pub(crate) async fn journaled_launch(
        &self,
        agent_run_id: &str,
    ) -> Result<JournaledLaunch, RunHostError> {
        let command = CommandJournal::launch_command(&self.database, agent_run_id)
            .await
            .map_err(storage)?
            .ok_or_else(|| storage("The chat launch has no journaled command."))?;
        let inputs = launch_inputs(&self.database, agent_run_id)
            .await
            .map_err(storage)?;
        Ok(JournaledLaunch { command, inputs })
    }

    /// Sends the run's journaled `launchThread` and settles the answer.
    pub(crate) async fn send_launch(
        &self,
        endpoint: &SupervisedEndpoint,
        effect_id: &str,
        lease_owner: &str,
        launch: &JournaledLaunch,
    ) -> Result<(), RunHostError> {
        let JournaledLaunch { command, inputs } = launch;
        let fail = |code: &'static str, message: String, cleaned: bool| async move {
            settle_failed(&self.runs, effect_id, lease_owner, code, &message, cleaned).await?;
            Err::<(), _>(RunHostError::Rejected { message })
        };
        if command.state == "rejected" {
            return fail(
                "chat_launch_rejected",
                "T3 refused the launch.".into(),
                true,
            )
            .await;
        }
        if command.payload_digest != inputs.digest() {
            return fail(
                "chat_launch_changed",
                "The launch no longer matches what was journaled.".into(),
                true,
            )
            .await;
        }
        let Some(provider) = provider_instance(&inputs.provider) else {
            return fail(
                "chat_provider_unsupported",
                format!("The chat host cannot run {}.", inputs.provider),
                true,
            )
            .await;
        };
        // The run names the environment its thread was minted for; a launch
        // sent anywhere else could never be found, stopped or followed up.
        let environment = agent_run::Entity::find_by_id(&command.agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .and_then(|run| run.t3_environment_id);
        if environment.as_deref() != Some(endpoint.environment_id()) {
            return fail(
                "chat_environment_changed",
                "The chat host's environment changed before the launch was confirmed.".into(),
                true,
            )
            .await;
        }
        let bearer = endpoint.bearer_token();
        let project = match ensure_project(endpoint.origin(), &bearer, &inputs.folder).await {
            Ok(project) => project,
            Err(ProjectError::Transport(message)) => return Err(pending(message)),
            Err(ProjectError::Rejected(message)) => {
                return fail("chat_project_rejected", message, true).await
            }
        };
        let connection = self
            .access
            .open_connection(&endpoint)
            .await
            .map_err(pending)?;
        let account = match account_for(&connection, &project, provider, None).await {
            Ok(account) => account,
            Err(AccountError::Transport(error)) => return Err(pending(error)),
            Err(AccountError::AllOff(message) | AccountError::ChosenUnavailable(message)) => {
                return fail("chat_provider_disabled", message, true).await
            }
        };
        // An End may have landed while the project was ensured; an ended run
        // is never launched. The launch is withdrawn, not failed, so the End
        // stays the run's outcome, and its cleanup interrupts whatever an
        // earlier attempt started.
        if has_ended(&self.database, &command.agent_run_id)
            .await
            .map_err(storage)?
        {
            withdraw_ended(
                &self.runs,
                &self.database,
                effect_id,
                lease_owner,
                &command.agent_run_id,
            )
            .await?;
            return Err(RunHostError::Rejected {
                message: "The chat run ended before its launch was sent.".into(),
            });
        }
        let message_id = command.message_id.as_deref().unwrap_or_default();
        let built = launch_thread(&LaunchThread {
            command_id: &command.command_id,
            thread_id: &command.thread_id,
            project_id: &project,
            title: UNNAMED_CHAT,
            generate_title: generates_name(&inputs.provider),
            instance_id: &account,
            model: inputs
                .model
                .as_deref()
                .unwrap_or_else(|| default_model(provider)),
            runtime_mode: RuntimeMode::ApprovalRequired,
            worktree_path: &inputs.folder,
            initial_message: Some((message_id, &inputs.prompt)),
        });
        let reply = match connection.call(built.tag, built.payload).await {
            Ok(reply) => reply,
            Err(RpcError::Rejected { tag, message }) => {
                CommandJournal::mark_rejected(&self.database, &command.command_id, &message)
                    .await
                    .map_err(storage)?;
                return fail("chat_launch_rejected", format!("{tag}: {message}"), true).await;
            }
            Err(error) => return Err(pending(error)),
        };
        // A test may drop the reply here, as a crash after T3 accepted would.
        self.after_reply().await?;
        CommandJournal::mark_accepted(
            &self.database,
            &command.command_id,
            reply.get("sequence").and_then(Value::as_i64),
        )
        .await
        .map_err(storage)?;
        let projection = match ThreadProjection::from_answer(&reply)
            .filter(|projection| projection.thread.worktree_path.is_some())
        {
            Some(projection) => projection,
            None => match read_projection(endpoint.origin(), &bearer, &command.thread_id).await {
                ProjectionRead::Present(projection) => projection,
                _ => return Err(pending("The launched thread could not be read back.")),
            },
        };
        self.settle_present(
            &connection,
            effect_id,
            lease_owner,
            &command.agent_run_id,
            &command.thread_id,
            &inputs.folder,
            &projection,
            false,
        )
        .await
    }

    /// Settles a launch whose thread T3 holds: started when the thread is in
    /// the decided folder, else failed with its runs interrupted.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn settle_present(
        &self,
        connection: &RpcConnection,
        effect_id: &str,
        lease_owner: &str,
        agent_run_id: &str,
        thread_id: &str,
        folder: &str,
        projection: &ThreadProjection,
        adopted: bool,
    ) -> Result<(), RunHostError> {
        if projection.thread.worktree_path.as_deref() == Some(folder) {
            return settle_started(
                &self.runs,
                effect_id,
                lease_owner,
                thread_id,
                projection.thread.created_at.as_deref(),
                adopted,
            )
            .await;
        }
        let interrupted = interrupt_active_runs(
            &self.database,
            connection,
            agent_run_id,
            thread_id,
            projection,
            "ticketry_folder_mismatch",
        )
        .await
        .map_err(storage)?;
        let message = "T3 started the chat in a different folder.".to_owned();
        settle_failed(
            &self.runs,
            effect_id,
            lease_owner,
            "chat_folder_mismatch",
            &message,
            matches!(interrupted, Interrupted::Settled { .. }),
        )
        .await?;
        Err(RunHostError::Rejected { message })
    }
}

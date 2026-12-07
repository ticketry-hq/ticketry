//! [`ChatRunHost`]: the chat host as a place runs live.
//!
//! It supplies the participant that joins the Terminal Launch preparation
//! transaction, sends and settles a launch that is already prepared and
//! leased, delivers follow-ups as journaled commands, and stops a run's T3
//! work. Recovery of launches and follow-ups with no recorded answer is
//! [`crate::ChatLaunchRecovery`].

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::agent_run;
use ticketry_launch::{ChatStartRequest, RunHost, RunHostError};
use ticketry_runs::{LaunchPreparationParticipant, RunHostKind, RunsServices};

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{digest, CommandJournal, CommandKind, JournaledCommand};
use crate::host_access::HostAccess;
use crate::launch_participant::{mint_id, ChatLaunchParticipant};
use crate::launch_send::{pending, storage};
use crate::orchestration_commands::dispatch_message;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_interrupt::{interrupt_active_runs, Interrupted};
use crate::supervisor::ChatHostSupervisor;
use crate::thread_projection::{read_projection, ProjectionRead};

/// Called after T3 answers a `launchThread` and before Ticketry records the
/// answer; returning true drops the answer as a crash would.
#[cfg(feature = "test-checkpoints")]
pub type AfterReplyCheckpoint = Arc<dyn Fn() -> bool + Send + Sync>;

/// The supervised T3 host as a [`RunHost`].
pub struct ChatRunHost {
    pub(crate) access: HostAccess,
    pub(crate) database: DatabaseConnection,
    pub(crate) runs: RunsServices,
    participant: ChatLaunchParticipant,
    #[cfg(feature = "test-checkpoints")]
    after_reply: std::sync::Mutex<Option<AfterReplyCheckpoint>>,
}

impl std::fmt::Debug for ChatRunHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatRunHost")
            .field("ready", &self.access.is_ready())
            .finish_non_exhaustive()
    }
}

impl ChatRunHost {
    /// A run host over `supervisor`'s sidecar and the Ticketry `database`.
    pub fn new(supervisor: Arc<ChatHostSupervisor>, database: DatabaseConnection) -> Arc<Self> {
        Arc::new(Self::with_access(
            HostAccess::Supervised(supervisor),
            database,
        ))
    }

    pub(crate) fn with_access(access: HostAccess, database: DatabaseConnection) -> Self {
        Self {
            participant: ChatLaunchParticipant {
                access: access.clone(),
            },
            access,
            runs: RunsServices::new(database.clone()),
            database,
            #[cfg(feature = "test-checkpoints")]
            after_reply: std::sync::Mutex::new(None),
        }
    }

    /// Installs the checkpoint run after each `launchThread` answer.
    #[cfg(feature = "test-checkpoints")]
    pub fn set_after_reply_checkpoint(&self, checkpoint: Option<AfterReplyCheckpoint>) {
        *self.after_reply.lock().unwrap() = checkpoint;
    }

    pub(crate) async fn after_reply(&self) -> Result<(), RunHostError> {
        #[cfg(feature = "test-checkpoints")]
        {
            let checkpoint = self.after_reply.lock().unwrap().clone();
            if checkpoint.is_some_and(|checkpoint| checkpoint()) {
                return Err(pending("the test checkpoint dropped the reply"));
            }
        }
        Ok(())
    }

    /// The statuses of the chat run's T3 runs, oldest first; `None` when the
    /// thread cannot be read. Used only by the pinned recovery test.
    #[cfg(feature = "test-checkpoints")]
    pub async fn t3_run_statuses(&self, agent_run_id: &str) -> Option<Vec<String>> {
        let endpoint = self.ready_endpoint().ok()?;
        let thread_id = self.thread_of(agent_run_id).await.ok()?;
        match read_projection(endpoint.origin(), &endpoint.bearer_token(), &thread_id).await {
            ProjectionRead::Present(projection) => {
                Some(projection.runs.into_iter().map(|run| run.status).collect())
            }
            _ => None,
        }
    }

    /// The host's Ready epoch (see [`HostAccess::ready_epoch`]).
    pub(crate) fn ready_epoch(&self) -> u64 {
        self.access.ready_epoch()
    }

    pub(crate) fn ready_endpoint(&self) -> Result<Arc<SupervisedEndpoint>, RunHostError> {
        self.access
            .endpoint()
            .filter(|_| self.access.is_ready())
            .ok_or(RunHostError::Unavailable)
    }

    async fn thread_of(&self, agent_run_id: &str) -> Result<String, RunHostError> {
        agent_run::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|run| run.host == RunHostKind::T3Thread.as_str())
            .and_then(|run| run.t3_thread_id)
            .ok_or(RunHostError::Unsupported)
    }
}

#[async_trait]
impl RunHost for ChatRunHost {
    fn is_ready(&self) -> bool {
        self.access.is_ready()
    }

    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(&self.participant)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        let endpoint = self.ready_endpoint()?;
        let launch = self.journaled_launch(&request.agent_run_id).await?;
        self.send_launch(&endpoint, &request.effect_id, &request.lease_owner, &launch)
            .await
    }

    /// Interrupts every active T3 run of the chat run and confirms none is left.
    async fn end_and_confirm(&self, agent_run_id: &str) -> Result<(), RunHostError> {
        let endpoint = self.ready_endpoint()?;
        let thread_id = self.thread_of(agent_run_id).await?;
        let bearer = endpoint.bearer_token();
        let projection = match read_projection(endpoint.origin(), &bearer, &thread_id).await {
            ProjectionRead::Present(projection) => projection,
            ProjectionRead::Missing => return Ok(()),
            ProjectionRead::Unreachable => return Err(pending("the thread could not be read")),
        };
        let connection = RpcConnection::open(endpoint.origin(), &bearer)
            .await
            .map_err(pending)?;
        match interrupt_active_runs(
            &self.database,
            &connection,
            agent_run_id,
            &thread_id,
            &projection,
            "ticketry_run_ended",
        )
        .await
        .map_err(storage)?
        {
            Interrupted::Settled { .. } => Ok(()),
            Interrupted::Unconfirmed => Err(pending("an interrupt was not answered")),
        }
    }

    /// The Work Item's chat runs that have not ended.
    async fn live_runs(&self, work_item_id: &str) -> Result<Vec<String>, RunHostError> {
        Ok(agent_run::Entity::find()
            .filter(agent_run::Column::IssueId.eq(work_item_id))
            .filter(agent_run::Column::Host.eq(RunHostKind::T3Thread.as_str()))
            .filter(agent_run::Column::EndedAt.is_null())
            .all(&self.database)
            .await
            .map_err(storage)?
            .into_iter()
            .map(|run| run.id)
            .collect())
    }

    /// Journals and sends one follow-up. No Phase 2 caller.
    async fn deliver(&self, agent_run_id: &str, text: &str) -> Result<(), RunHostError> {
        let endpoint = self.ready_endpoint()?;
        let thread_id = self.thread_of(agent_run_id).await?;
        let command_id = mint_id("ticketry-message-command");
        let message_id = mint_id("ticketry-message");
        let command = dispatch_message(&command_id, &thread_id, &message_id, text);
        let payload = command.payload.to_string();
        CommandJournal::record_in(
            &self.database,
            &JournaledCommand {
                command_id: command_id.clone(),
                agent_run_id: agent_run_id.to_owned(),
                kind: CommandKind::DispatchMessage,
                thread_id,
                message_id: Some(message_id),
                payload_digest: digest(&[&payload]),
                payload: Some(payload),
                state: "pending".to_owned(),
            },
        )
        .await
        .map_err(storage)?;
        let connection = RpcConnection::open(endpoint.origin(), &endpoint.bearer_token())
            .await
            .map_err(pending)?;
        match connection.call(command.tag, command.payload).await {
            Ok(reply) => {
                let sequence = reply.get("sequence").and_then(serde_json::Value::as_i64);
                CommandJournal::mark_accepted(&self.database, &command_id, sequence)
                    .await
                    .map_err(storage)?;
                Ok(())
            }
            Err(RpcError::Rejected { message, .. }) => {
                CommandJournal::mark_rejected(&self.database, &command_id, &message)
                    .await
                    .map_err(storage)?;
                Err(RunHostError::Rejected { message })
            }
            Err(error) => Err(pending(error)),
        }
    }
}

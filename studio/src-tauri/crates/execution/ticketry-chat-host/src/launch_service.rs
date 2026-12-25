//! [`ChatRunHost`]: the chat host as a place runs live.
//!
//! It supplies the participant that joins the Terminal Launch preparation
//! transaction, sends and settles a launch that is already prepared and
//! leased, delivers keyed follow-ups as journaled commands, stops a run's T3 work,
//! and says whether a run is live, still ending, or ended. For a person it reads
//! a run's chat, sends a reply and answers a request. Recovery of launches and follow-ups with no recorded answer is
//! [`crate::ChatLaunchRecovery`].
//!
//! A ticket launch needs the injected [`TicketRunAuthority`] and reconciled
//! run-server names; without either the host refuses ticket launches while
//! Conversations go on.

use crate::switch_pending::SwitchPending;
use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::agent_run;
use ticketry_launch::{
    ChatStartRequest, ConversationRead, Delivery, PersonAnswer, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{LaunchPreparationParticipant, RunHostKind, RunsServices, work_item_id_forms};

use crate::attached_host::AttachedHost;
use crate::chat_endpoint::ChatEndpoint;
use crate::chat_endpoint::SupervisedEndpoint;
use crate::command_journal::CommandJournal;
use crate::host_access::HostAccess;
use crate::launch_participant::ChatLaunchParticipant;
use crate::launch_send::{pending, storage};
use crate::run_cleanup::{CleanupConfirmation, confirm_cleanup, idle_bound};
use crate::run_grant::TicketRunAuthority;
use crate::run_servers::NamesReconciled;
use crate::supervisor::ChatHostSupervisor;
#[cfg(feature = "test-checkpoints")]
use crate::thread_projection::{ProjectionRead, read_projection};
use crate::ticket_launch::send_ticket_launch;

/// Called after T3 answers a `launchThread` and before Ticketry records the
/// answer; returning true drops the answer as a crash would.
#[cfg(feature = "test-checkpoints")]
pub type AfterReplyCheckpoint = Arc<dyn Fn() -> bool + Send + Sync>;

/// The supervised T3 host as a [`RunHost`].
pub struct ChatRunHost {
    pub(crate) access: HostAccess,
    pub(crate) database: DatabaseConnection,
    pub(crate) runs: RunsServices,
    pub(crate) ticket_authority: Option<TicketRunAuthority>,
    pub(crate) names: Arc<NamesReconciled>,
    participant: ChatLaunchParticipant,
    /// The desktop's switch-pending flag, once it hands it over (plan D17).
    switch: std::sync::OnceLock<SwitchPending>,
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
    /// `ticket_authority` comes from the MCP runtime; without it the host
    /// takes Conversations only.
    pub fn new(
        supervisor: Arc<ChatHostSupervisor>,
        database: DatabaseConnection,
        ticket_authority: Option<TicketRunAuthority>,
    ) -> Arc<Self> {
        Arc::new(Self::with_access(
            HostAccess::Supervised(supervisor),
            database,
            ticket_authority,
        ))
    }

    /// A run host over the user's own T3 server (plan S5). Run servers there
    /// carry this install's tag, and nothing server-wide is changed.
    pub fn attached(
        host: Arc<AttachedHost>,
        database: DatabaseConnection,
        ticket_authority: Option<TicketRunAuthority>,
    ) -> Arc<Self> {
        Arc::new(Self::with_access(
            HostAccess::Attached(host),
            database,
            ticket_authority,
        ))
    }

    pub(crate) fn with_access(
        access: HostAccess,
        database: DatabaseConnection,
        ticket_authority: Option<TicketRunAuthority>,
    ) -> Self {
        let names = Arc::new(NamesReconciled::new(access.run_server_names()));
        Self {
            participant: ChatLaunchParticipant {
                access: access.clone(),
                names: names.clone(),
            },
            ticket_authority,
            names,
            access,
            runs: RunsServices::new(database.clone()),
            database,
            switch: std::sync::OnceLock::new(),
            #[cfg(feature = "test-checkpoints")]
            after_reply: std::sync::Mutex::new(None),
        }
    }

    /// Follows `flag`: while it is set, new chats and ticket launches are
    /// refused `chat_host_unavailable` (plan D17). Ignored after the first.
    pub fn follow_switch(&self, flag: SwitchPending) {
        let _ = self.switch.set(flag);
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
        let endpoint = self.checked_endpoint().await.ok()?;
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

    pub(crate) async fn checked_endpoint(&self) -> Result<Arc<SupervisedEndpoint>, RunHostError> {
        let endpoint = self.ready_endpoint()?;
        if !endpoint.environment_is_current().await {
            return Err(RunHostError::Unavailable);
        }
        Ok(endpoint)
    }

    #[cfg(feature = "test-checkpoints")]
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

    /// Ready, run-server names reconciled, and the ticket authority present.
    fn accepts_ticket_launches(&self) -> bool {
        self.access.is_ready()
            && self.names.is_set()
            && self.ticket_authority.is_some()
            && !self.switching_servers()
    }

    fn switching_servers(&self) -> bool {
        self.switch.get().is_some_and(SwitchPending::is_set)
    }

    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(&self.participant)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        let endpoint = self.checked_endpoint().await?;
        let thread = crate::run_threads::thread_for_run(
            &self.database,
            endpoint.environment_id(),
            &request.agent_run_id,
        )
        .await
        .map_err(storage)?;
        if !matches!(thread, crate::RunThread::Thread(_)) {
            return Err(RunHostError::Unavailable);
        }
        if request.ticket.is_some() {
            if self.ticket_authority.is_none() {
                return Err(RunHostError::Unavailable);
            }
            let steps = CommandJournal::launch_steps(&self.database, &request.agent_run_id)
                .await
                .map_err(storage)?
                .ok_or_else(|| storage("The ticket launch has no journaled steps."))?;
            return send_ticket_launch(self, &endpoint, &request, &steps).await;
        }
        let launch = self.journaled_launch(&request.agent_run_id).await?;
        self.send_launch(&endpoint, &request.effect_id, &request.lease_owner, &launch)
            .await
    }

    /// Interrupts the run's T3 work, waits for its thread to go idle, then
    /// switches its server off and removes it. Pending while any step is
    /// unconfirmed. Callers record the end first (`end_chat_run`).
    async fn end_and_confirm(&self, agent_run_id: &str) -> Result<(), RunHostError> {
        let endpoint = self.checked_endpoint().await?;
        let thread = crate::run_threads::thread_for_run(
            &self.database,
            endpoint.environment_id(),
            agent_run_id,
        )
        .await
        .map_err(storage)?;
        if !matches!(thread, crate::RunThread::Thread(_)) {
            return Err(RunHostError::Unavailable);
        }
        match confirm_cleanup(self, &endpoint, agent_run_id, idle_bound()).await? {
            CleanupConfirmation::Done => Ok(()),
            CleanupConfirmation::Pending(reason) => Err(pending(reason)),
        }
    }

    /// The Work Item's chat runs that have not ended, whichever spelling of
    /// its id the run recorded.
    async fn live_runs(&self, work_item_id: &str) -> Result<Vec<String>, RunHostError> {
        let environment = self.ready_endpoint()?.environment_id().to_owned();
        Ok(agent_run::Entity::find()
            .filter(agent_run::Column::IssueId.is_in(work_item_id_forms(work_item_id)))
            .filter(agent_run::Column::T3EnvironmentId.eq(environment))
            .filter(agent_run::Column::Host.eq(RunHostKind::T3Thread.as_str()))
            .filter(agent_run::Column::EndedAt.is_null())
            .all(&self.database)
            .await
            .map_err(storage)?
            .into_iter()
            .map(|run| run.id)
            .collect())
    }

    /// Live while not ended (Unknown while the host is not Ready, since its
    /// T3 work cannot be read); Ending while its cleanup is unconfirmed.
    async fn standing(&self, agent_run_id: &str) -> Result<RunStanding, RunHostError> {
        let run = agent_run::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|run| run.host == RunHostKind::T3Thread.as_str())
            .ok_or(RunHostError::Unsupported)?;
        if self.access.endpoint().is_none_or(|endpoint| {
            run.t3_environment_id.as_deref() != Some(endpoint.environment_id())
        }) {
            return Ok(RunStanding::Unknown);
        }
        if run.ended_at.is_none() {
            return Ok(if self.access.is_ready() {
                RunStanding::Live
            } else {
                RunStanding::Unknown
            });
        }
        let cleanup = CommandJournal::cleanup_state(&self.database, agent_run_id)
            .await
            .map_err(storage)?;
        Ok(match cleanup.as_deref() {
            Some(state) if state != "confirmed" => RunStanding::Ending,
            _ => RunStanding::Ended,
        })
    }

    /// Sends one follow-up per key; see [`crate::follow_up_delivery`].
    async fn deliver(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        self.deliver_keyed(agent_run_id, text, key).await
    }

    async fn conversation(
        &self,
        agent_run_id: &str,
        after: Option<i64>,
    ) -> Result<ConversationRead, RunHostError> {
        self.read_conversation(agent_run_id, after).await
    }

    async fn chat_name(&self, agent_run_id: &str) -> Result<Option<String>, RunHostError> {
        self.read_chat_name(agent_run_id).await
    }

    async fn reply(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        self.reply_keyed(agent_run_id, text, key).await
    }

    async fn answer(
        &self,
        agent_run_id: &str,
        request_id: &str,
        answer: PersonAnswer,
        key: &str,
    ) -> Result<(), RunHostError> {
        self.answer_request(agent_run_id, request_id, answer, key)
            .await
    }
}

#[cfg(test)]
#[path = "launch_service_tests.rs"]
mod tests;

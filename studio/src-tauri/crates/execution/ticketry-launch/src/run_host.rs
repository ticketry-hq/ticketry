//! The host-neutral seam between a launch and the place its run lives.
//!
//! A terminal run lives in a tmux session; a chat run lives in a T3 thread.
//! Both are prepared through the same Terminal Launch transaction. A host
//! supplies the participant that joins that transaction and, for chat, sends
//! and settles a launch that is already prepared and leased. Ending a run and
//! listing live runs are shared so later phases can treat both hosts alike.
//!
//! [`ChatHostSlot`] is late-bound: the schema is composed before any chat host
//! exists, and the desktop fills the slot once its supervised host is up.

use std::fmt;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use ticketry_runs::LaunchPreparationParticipant;

use crate::chat_ticket::ChatTicket;
use crate::delegation::{DelegationRefusal, DelegationReport, DelegationRequest};
use crate::run_host_types::{Delivery, RunStanding};

/// What a chat host needs to send the first prompt of a prepared, leased
/// launch. Every T3 id was minted and journaled during preparation; this
/// request names none of them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatStartRequest {
    pub agent_run_id: String,
    pub effect_id: String,
    pub lease_owner: String,
    pub project_id: String,
    /// The folder the run was resolved to; the thread must report it back.
    pub worktree_path: String,
    pub provider: String,
    pub model: Option<String>,
    pub prompt: String,
    /// Present for a ticket launch, absent for a Conversation.
    pub ticket: Option<ChatTicket>,
}

/// Why a host could not do what was asked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RunHostError {
    /// No host is installed, or it is not Ready.
    Unavailable,
    /// The host refused the command; the message is the host's own.
    Rejected { message: String },
    /// This host does not take part in the asked operation.
    Unsupported,
    /// Ticketry's own storage failed.
    Storage { message: String },
    /// The outcome is unknown (lost reply, timeout); recovery resolves it.
    Pending { message: String },
}

impl fmt::Display for RunHostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("Chat host is not running"),
            Self::Rejected { message } => write!(formatter, "The chat host refused: {message}"),
            Self::Unsupported => formatter.write_str("This run host does not support that"),
            Self::Storage { message } => write!(formatter, "Run storage failed: {message}"),
            Self::Pending { message } => {
                write!(formatter, "The launch outcome is pending: {message}")
            }
        }
    }
}

impl std::error::Error for RunHostError {}

/// The failures the chat reopen patch can present to the caller.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RunReopenError {
    HostUnavailable,
    ThreadGone,
    Refused { message: String },
    Failed,
}

/// One place runs live.
#[async_trait]
pub trait RunHost: Send + Sync + 'static {
    /// True while the host can take a launch now.
    fn is_ready(&self) -> bool {
        true
    }

    /// True while the host can take a ticket launch now. A host that needs
    /// more than readiness for a ticket (a run authority, reconciled names)
    /// says so here.
    fn accepts_ticket_launches(&self) -> bool {
        self.is_ready()
    }

    /// True while a change of chat server is saved but not yet applied
    /// (plan D17): no new chat may start, on either server, until restart.
    /// Ending, watching and cleanup are unaffected.
    fn switching_servers(&self) -> bool {
        false
    }

    /// The participant that joins the Terminal Launch preparation transaction.
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError>;

    /// Sends and settles a launch that is already prepared and leased. `Ok`
    /// means settled; the caller reloads the run. Never prepares, never mints.
    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError>;

    /// Ends the run in its host and waits until the host confirms it.
    async fn end_and_confirm(&self, agent_run_id: &str) -> Result<(), RunHostError>;

    /// Unsettles a closed chat and commits its reopen after readback.
    async fn reopen(&self, _agent_run_id: &str) -> Result<(), RunReopenError> {
        Err(RunReopenError::HostUnavailable)
    }

    /// The live runs of one Work Item in this host.
    async fn live_runs(&self, work_item_id: &str) -> Result<Vec<String>, RunHostError>;

    /// Where one run stands in this host. Callers that need a run's end
    /// confirmed (serial claims, retries, replacement) admit only `Ended`.
    async fn standing(&self, agent_run_id: &str) -> Result<RunStanding, RunHostError>;

    /// Delivers a follow-up message once per `key`, the caller's root
    /// Automation Attempt (or its decision when it has none). A key already
    /// seen answers from its record without sending; an error means nothing
    /// was journaled for the key.
    async fn deliver(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError>;

    /// Like [`RunHost::deliver`], but sends at once instead of waiting for
    /// the thread to go idle: the host queues the message behind a turn in
    /// progress. A person's Run press uses it so the press never waits for
    /// an agent's turn to end (CDN-3634). A host that cannot queue delivers.
    async fn queue(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        self.deliver(agent_run_id, text, key).await
    }

    /// Renames the live run's thread, once, best-effort and unjournalled. A
    /// run with no live thread, or whose thread is not created yet, is left
    /// alone. An error changes nothing about the run; callers log it and go
    /// on. Hosts without threads do nothing.
    async fn retitle(&self, _agent_run_id: &str, _title: &str) -> Result<(), RunHostError> {
        Ok(())
    }

    /// Delegates a subtask of the calling ticket Chat run to a child thread
    /// (CDN-4087). Only the chat host can; every other host refuses.
    async fn delegate(
        &self,
        _request: DelegationRequest,
    ) -> Result<DelegationReport, DelegationRefusal> {
        Err(DelegationRefusal::new(
            "delegation_unsupported",
            "This run host cannot delegate to a subtask.",
        ))
    }

    /// True while the live run's thread is named but its create is not yet
    /// accepted by the host, so a rename now would reach no thread
    /// (CDN-3652). A caller that wants the thread renamed asks again later.
    /// An ended run, a run whose create was refused, and hosts without
    /// threads answer false.
    async fn awaits_thread(&self, _agent_run_id: &str) -> Result<bool, RunHostError> {
        Ok(false)
    }
}

/// The late-bound chat host. Empty until the desktop (or a test) installs one;
/// clones share the same slot.
#[derive(Clone, Default)]
pub struct ChatHostSlot {
    host: Arc<RwLock<Option<Arc<dyn RunHost>>>>,
    installed_at: Arc<RwLock<Option<Instant>>>,
}

impl ChatHostSlot {
    pub fn new() -> Self {
        Self::default()
    }

    /// Installs (or replaces) the chat host every clone of this slot sees.
    pub fn install(&self, host: Arc<dyn RunHost>) {
        *self.host.write().expect("chat host slot poisoned") = Some(host);
        *self.installed_at.write().expect("chat host slot poisoned") = Some(Instant::now());
    }

    /// Says a host is on its way before it exists: the desktop checks an
    /// installed release before starting it, and automated deliveries in that
    /// window wait as they would for a starting host. [`Self::install`]
    /// replaces the mark; [`Self::withdraw_expected_host`] removes it.
    pub fn expect_host(&self) {
        if self.host().is_none() {
            *self.installed_at.write().expect("chat host slot poisoned") = Some(Instant::now());
        }
    }

    /// No host is coming after all (a damaged install, or a start that
    /// returned none): an empty slot stops counting as starting.
    pub fn withdraw_expected_host(&self) {
        if self.host().is_none() {
            *self.installed_at.write().expect("chat host slot poisoned") = None;
        }
    }

    /// True while no host is installed but one is expected: the installed
    /// release is still being checked. Ticket launches then follow the saved
    /// default (and a Chat default waits) instead of running in a terminal.
    pub fn host_expected(&self) -> bool {
        self.host().is_none() && self.installed_at.read().expect("chat host slot poisoned").is_some()
    }

    /// True while the host is not taking ticket launches yet and was
    /// installed, or expected, less than `grace` ago: a host still starting
    /// up, whose refusal an automated delivery waits out instead of spending.
    pub fn is_starting(&self, grace: Duration) -> bool {
        let installed = *self.installed_at.read().expect("chat host slot poisoned");
        !self.accepts_ticket_launches() && installed.is_some_and(|at| at.elapsed() < grace)
    }

    /// Moves the install time back by `by`, as if the host had been
    /// installed that long ago.
    #[doc(hidden)]
    pub fn backdate_install(&self, by: Duration) {
        let mut installed = self.installed_at.write().expect("chat host slot poisoned");
        *installed = installed.and_then(|at| at.checked_sub(by));
    }

    /// The installed host, Ready or not.
    pub fn host(&self) -> Option<Arc<dyn RunHost>> {
        self.host.read().expect("chat host slot poisoned").clone()
    }

    /// True only when a host is installed and Ready.
    pub fn is_ready(&self) -> bool {
        self.host().is_some_and(|host| host.is_ready())
    }

    /// True only when a host is installed and accepts ticket launches now.
    pub fn accepts_ticket_launches(&self) -> bool {
        self.host()
            .is_some_and(|host| host.accepts_ticket_launches() && !host.switching_servers())
    }

    /// A run's standing through the installed host; `Unknown` when no host
    /// is installed or the host cannot answer.
    pub async fn standing(&self, agent_run_id: &str) -> RunStanding {
        match self.host() {
            Some(host) => host
                .standing(agent_run_id)
                .await
                .unwrap_or(RunStanding::Unknown),
            None => RunStanding::Unknown,
        }
    }

    /// The installed host when it is Ready, else [`RunHostError::Unavailable`].
    pub fn ready_host(&self) -> Result<Arc<dyn RunHost>, RunHostError> {
        self.host()
            .filter(|host| host.is_ready())
            .ok_or(RunHostError::Unavailable)
    }

    /// The host for a new Conversation: Ready and not switching chat servers.
    /// Run termination keeps using [`Self::ready_host`].
    pub fn ready_for_new_chat(&self) -> Result<Arc<dyn RunHost>, RunHostError> {
        self.ready_host().and_then(|host| {
            if host.switching_servers() {
                Err(RunHostError::Unavailable)
            } else {
                Ok(host)
            }
        })
    }

    /// Starts through the installed host; an empty or not-Ready slot refuses.
    pub async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.ready_host()?.start(request).await
    }
}

impl fmt::Debug for ChatHostSlot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChatHostSlot")
            .field("installed", &self.host().is_some())
            .finish()
    }
}

/// Every host a launch can use.
#[derive(Clone)]
pub struct RunHosts {
    pub terminal: Arc<dyn RunHost>,
    pub chat: ChatHostSlot,
}

impl fmt::Debug for RunHosts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RunHosts")
            .field("chat", &self.chat)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use sea_orm::DatabaseTransaction;
    use ticketry_runs::{LaunchIntent, RunsPersistenceError};

    use super::*;

    #[derive(Default)]
    struct FakeHost {
        ready: AtomicBool,
        switching: AtomicBool,
        starts: AtomicUsize,
    }

    #[async_trait]
    impl LaunchPreparationParticipant for FakeHost {
        async fn prepare_in(
            &self,
            _transaction: &DatabaseTransaction,
            _intent: &LaunchIntent,
            _reused: bool,
        ) -> Result<(), RunsPersistenceError> {
            Ok(())
        }
    }

    #[async_trait]
    impl RunHost for FakeHost {
        fn is_ready(&self) -> bool {
            self.ready.load(Ordering::SeqCst)
        }
        fn switching_servers(&self) -> bool {
            self.switching.load(Ordering::SeqCst)
        }
        fn preparation_participant(
            &self,
        ) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
            Ok(self)
        }
        async fn start(&self, _request: ChatStartRequest) -> Result<(), RunHostError> {
            self.starts.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        async fn end_and_confirm(&self, _run: &str) -> Result<(), RunHostError> {
            Err(RunHostError::Unsupported)
        }
        async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
            Ok(Vec::new())
        }
        async fn standing(&self, run: &str) -> Result<RunStanding, RunHostError> {
            match run {
                "ended" => Ok(RunStanding::Ended),
                "ending" => Ok(RunStanding::Ending),
                _ => Err(RunHostError::Unsupported),
            }
        }
        async fn deliver(
            &self,
            _run: &str,
            _text: &str,
            key: &str,
        ) -> Result<Delivery, RunHostError> {
            match key {
                "sent" => Ok(Delivery::Sent),
                _ => Err(RunHostError::Unsupported),
            }
        }
    }

    fn request() -> ChatStartRequest {
        ChatStartRequest {
            agent_run_id: "run".into(),
            effect_id: "effect".into(),
            lease_owner: "owner".into(),
            project_id: "project".into(),
            worktree_path: "/tmp".into(),
            provider: "claude".into(),
            model: None,
            prompt: "reply with ok".into(),
            ticket: None,
        }
    }

    #[test]
    fn an_expected_host_counts_as_starting_until_withdrawn_or_past_the_grace() {
        let grace = Duration::from_secs(120);
        let slot = ChatHostSlot::new();
        assert!(!slot.is_starting(grace), "nothing installed or expected");
        slot.expect_host();
        assert!(slot.is_starting(grace), "expected while the install is checked");
        slot.backdate_install(Duration::from_secs(121));
        assert!(!slot.is_starting(grace), "the grace bounds the wait");
        slot.expect_host();
        slot.withdraw_expected_host();
        assert!(!slot.is_starting(grace), "withdrawn");
        let host = Arc::new(FakeHost::default());
        slot.install(host.clone());
        slot.withdraw_expected_host();
        assert!(slot.is_starting(grace), "an installed host is not withdrawn");
        host.ready.store(true, Ordering::SeqCst);
        assert!(!slot.is_starting(grace), "Ready");
    }

    #[tokio::test]
    async fn an_empty_slot_is_not_ready_and_refuses_to_start() {
        let slot = ChatHostSlot::new();
        assert!(!slot.is_ready());
        assert_eq!(slot.start(request()).await, Err(RunHostError::Unavailable));
        assert!(matches!(slot.ready_host(), Err(RunHostError::Unavailable)));
    }

    #[tokio::test]
    async fn a_filled_slot_delegates_only_while_ready() {
        let slot = ChatHostSlot::new();
        let host = Arc::new(FakeHost::default());
        slot.clone().install(host.clone());
        assert!(!slot.is_ready(), "installed but not Ready");
        assert_eq!(slot.start(request()).await, Err(RunHostError::Unavailable));
        host.ready.store(true, Ordering::SeqCst);
        assert!(slot.is_ready());
        assert_eq!(slot.start(request()).await, Ok(()));
        assert_eq!(host.starts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn only_a_ready_host_accepts_ticket_launches() {
        let slot = ChatHostSlot::new();
        assert!(!slot.accepts_ticket_launches(), "no host installed");
        let host = Arc::new(FakeHost::default());
        slot.install(host.clone());
        assert!(!slot.accepts_ticket_launches(), "not Ready");
        host.ready.store(true, Ordering::SeqCst);
        assert!(
            slot.accepts_ticket_launches(),
            "the default follows is_ready"
        );
    }

    /// Plan D17: while a server switch is pending, new chats and ticket
    /// launches are refused, but the host stays Ready for ending runs.
    #[test]
    fn a_pending_server_switch_refuses_new_chats_only() {
        let slot = ChatHostSlot::new();
        let host = Arc::new(FakeHost::default());
        slot.install(host.clone());
        host.ready.store(true, Ordering::SeqCst);
        assert!(slot.ready_for_new_chat().is_ok());
        host.switching.store(true, Ordering::SeqCst);
        assert_eq!(slot.ready_for_new_chat().err(), Some(RunHostError::Unavailable));
        assert!(!slot.accepts_ticket_launches());
        assert!(slot.ready_host().is_ok(), "termination still reaches the host");
        host.switching.store(false, Ordering::SeqCst);
        assert!(slot.ready_for_new_chat().is_ok());
        assert!(slot.accepts_ticket_launches());
    }

    #[tokio::test]
    async fn a_slot_answers_unknown_unless_its_host_can_say() {
        let slot = ChatHostSlot::new();
        assert_eq!(slot.standing("ended").await, RunStanding::Unknown);
        slot.install(Arc::new(FakeHost::default()));
        assert_eq!(slot.standing("ended").await, RunStanding::Ended);
        assert_eq!(slot.standing("ending").await, RunStanding::Ending);
        assert_eq!(slot.standing("other").await, RunStanding::Unknown);
        assert!(RunStanding::Ended.is_ended());
        assert!(!RunStanding::Ending.is_ended());
    }

    #[tokio::test]
    async fn the_default_retitle_answers_ok_and_does_nothing() {
        let host = FakeHost::default();
        assert_eq!(
            RunHost::retitle(&host, "run", "KEY \u{b7} Name \u{b7} Done").await,
            Ok(())
        );
        assert_eq!(host.starts.load(Ordering::SeqCst), 0, "nothing else was asked");
    }

    #[tokio::test]
    async fn an_installed_host_takes_the_delivery_key() {
        let slot = ChatHostSlot::new();
        slot.install(Arc::new(FakeHost::default()));
        let host = slot.host().unwrap();
        assert_eq!(
            host.deliver("run", "go on", "sent").await,
            Ok(Delivery::Sent)
        );
        assert_eq!(
            host.deliver("run", "go on", "other").await,
            Err(RunHostError::Unsupported)
        );
    }
}

use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};
use ticketry_workspace_runtime::MoveDestination;

use super::*;

const SOURCE_RUN: &str = "source-run";
const SOURCE_THREAD: &str = "thread-with-history";
const SIBLING_RUN: &str = "other-source-run";
const DESTINATION_RUN: &str = "continuation-run";
const HISTORY: &str = "earlier conversation";

#[derive(Debug, Eq, PartialEq)]
struct Run {
    ticket: &'static str,
    thread: String,
    workflow: bool,
    mid_turn: bool,
    moved: bool,
    continues: Option<String>,
}

#[derive(Default)]
struct FakeT3Server {
    threads: HashMap<String, String>,
    departed_threads: HashSet<String>,
    runs: HashMap<String, Run>,
}

#[derive(Default)]
struct Attempt {
    intent: Option<(ConversationMove, ConversationDelivery)>,
    receipt: Option<MoveCodeTransfer>,
    prepared: Option<PreparedChat>,
    settled: Option<ConversationMoveResult>,
    holding: bool,
    pending: bool,
}

struct Backends {
    source: FakeT3Server,
    destination: FakeT3Server,
    attempt: Attempt,
    effects: Vec<&'static str>,
    refuse_git: bool,
    refuse_destination: bool,
    settlement_error: Option<ConversationMoveError>,
    close_after_commit: bool,
}

struct Fakes(Mutex<Backends>);

impl Fakes {
    fn new(workflow: bool) -> Self {
        let mut source = FakeT3Server::default();
        source.threads.insert(SOURCE_THREAD.into(), HISTORY.into());
        source
            .threads
            .insert("sibling-thread".into(), "unrelated".into());
        for (id, thread, workflow) in [
            (SOURCE_RUN, SOURCE_THREAD, workflow),
            (SIBLING_RUN, "sibling-thread", !workflow),
        ] {
            source.runs.insert(
                id.into(),
                Run {
                    ticket: "ticket",
                    thread: thread.into(),
                    workflow,
                    mid_turn: false,
                    moved: false,
                    continues: None,
                },
            );
        }
        Self(Mutex::new(Backends {
            source,
            destination: FakeT3Server::default(),
            attempt: Attempt::default(),
            effects: Vec::new(),
            refuse_git: false,
            refuse_destination: false,
            settlement_error: None,
            close_after_commit: false,
        }))
    }
}

fn request() -> ConversationMove {
    ConversationMove {
        operation_id: Uuid::new_v4(),
        ticket_id: "ticket".into(),
        source_run_id: SOURCE_RUN.into(),
        destination_mac_id: "destination".into(),
    }
}

#[async_trait]
impl ConversationMovePort for Fakes {
    async fn claim(
        &self,
        request: &ConversationMove,
        delivery: ConversationDelivery,
    ) -> Result<MoveClaim, ConversationMoveError> {
        let mut state = self.0.lock().unwrap();
        if let Some((bound, mode)) = &state.attempt.intent {
            if bound != request || *mode != delivery {
                return Err(ConversationMoveError::RequestChanged);
            }
        }
        if let Some(settled) = state.attempt.settled.clone() {
            return Ok(MoveClaim::AlreadySettled(settled));
        }
        if state.attempt.pending {
            return Ok(MoveClaim::ResumeSettlement(
                state.attempt.prepared.clone().unwrap(),
            ));
        }
        if state.attempt.holding {
            return Err(ConversationMoveError::MoveInProgress);
        }
        let run = state
            .source
            .runs
            .get(&request.source_run_id)
            .filter(|run| {
                run.ticket == request.ticket_id
                    && !run.moved
                    && !state.source.departed_threads.contains(&run.thread)
            })
            .ok_or(ConversationMoveError::SourceNotLive)?;
        if state
            .source
            .runs
            .values()
            .any(|run| run.ticket == request.ticket_id && run.mid_turn)
        {
            return Err(ConversationMoveError::SourceTicketInTurn);
        }
        let source = SourceChat {
            mac_id: "source".into(),
            t3_thread_id: run.thread.clone(),
            workflow_chat: run.workflow,
        };
        state.effects.push("claim");
        state.attempt.intent = Some((request.clone(), delivery));
        state.attempt.holding = true;
        Ok(MoveClaim::Proceed(source))
    }

    async fn transfer_code(
        &self,
        request: &ConversationMove,
    ) -> Result<MoveCodeTransfer, ConversationMoveError> {
        let mut state = self.0.lock().unwrap();
        if state.refuse_git {
            return Err(ConversationMoveError::Code(MoveCodeError::PushFailed));
        }
        if let Some(receipt) = &state.attempt.receipt {
            return Ok(receipt.clone());
        }
        let receipt = MoveCodeTransfer {
            operation_id: request.operation_id.to_string(),
            task_id: request.ticket_id.clone(),
            branch: "ticket-branch".into(),
            commit: "a".repeat(40),
            expected: MoveDestination {
                module_folder: true,
                ..Default::default()
            },
        };
        state.effects.push("code-receipted");
        state.attempt.receipt = Some(receipt.clone());
        Ok(receipt)
    }

    async fn prepare_destination(
        &self,
        request: &ConversationMove,
        source: &SourceChat,
        code: &MoveCodeTransfer,
        delivery: ConversationDelivery,
    ) -> Result<PreparedChat, ConversationMoveError> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(state.attempt.receipt.as_ref(), Some(code));
        assert!(!state.source.runs.get(&request.source_run_id).unwrap().moved);
        if state.refuse_destination {
            return Err(ConversationMoveError::DestinationUnavailable);
        }
        if let Some(prepared) = &state.attempt.prepared {
            return Ok(prepared.clone());
        }
        let (thread, history) = match delivery {
            ConversationDelivery::FreshWithHandoff => (
                "fresh-thread".into(),
                format!("Earlier chat: {}/{}", source.mac_id, source.t3_thread_id),
            ),
            _ => (
                source.t3_thread_id.clone(),
                state
                    .source
                    .threads
                    .get(&source.t3_thread_id)
                    .unwrap()
                    .clone(),
            ),
        };
        state.effects.push("prepared");
        state.destination.threads.insert(thread.clone(), history);
        if delivery != ConversationDelivery::FreshWithHandoff {
            state
                .source
                .departed_threads
                .insert(source.t3_thread_id.clone());
        }
        let prepared = PreparedChat {
            run_id: DESTINATION_RUN.into(),
            t3_thread_id: thread,
        };
        state.attempt.prepared = Some(prepared.clone());
        Ok(prepared)
    }

    async fn settle(
        &self,
        request: &ConversationMove,
        prepared: &PreparedChat,
    ) -> Result<ConversationMoveResult, ConversationMoveError> {
        let mut state = self.0.lock().unwrap();
        if let Some(settled) = &state.attempt.settled {
            return Ok(settled.clone());
        }
        assert_eq!(state.attempt.prepared.as_ref(), Some(prepared));
        if let Some(error) = state.settlement_error.take() {
            state.attempt.pending = true;
            return Err(error);
        }

        let delivery = state.attempt.intent.as_ref().unwrap().1;
        let origin = state.source.runs.get_mut(&request.source_run_id).unwrap();
        origin.moved = true;
        let workflow = origin.workflow;
        state.destination.runs.insert(
            prepared.run_id.clone(),
            Run {
                ticket: "ticket",
                thread: prepared.t3_thread_id.clone(),
                workflow,
                mid_turn: false,
                moved: false,
                continues: Some(request.source_run_id.clone()),
            },
        );
        state.effects.push("settled");
        state.attempt.holding = false;
        state.attempt.pending = false;
        let settled = ConversationMoveResult {
            source_run_id: request.source_run_id.clone(),
            destination_run_id: prepared.run_id.clone(),
            delivery,
        };
        state.attempt.settled = Some(settled.clone());
        if state.close_after_commit {
            return Err(ConversationMoveError::SettlementPending);
        }
        Ok(settled)
    }

    async fn release_refused(
        &self,
        request: &ConversationMove,
    ) -> Result<(), ConversationMoveError> {
        let mut state = self.0.lock().unwrap();
        let source = &state.source.runs[&request.source_run_id];
        assert!(!source.moved);
        assert!(!state.source.departed_threads.contains(&source.thread));
        state.effects.push("refused");
        state.attempt.holding = false;
        Ok(())
    }
}

#[tokio::test]
async fn unproven_and_sibling_mid_turn_refuse_before_any_claim_or_git() {
    let servers = Fakes::new(true);
    let request = request();
    assert_eq!(
        move_conversation(&request, ConversationProof::Unproven, &servers).await,
        Err(ConversationMoveError::ProofRequired)
    );
    servers
        .0
        .lock()
        .unwrap()
        .source
        .runs
        .get_mut(SIBLING_RUN)
        .unwrap()
        .mid_turn = true;
    assert_eq!(
        move_conversation(
            &request,
            ConversationProof::PreservesTrackedWorktree,
            &servers
        )
        .await,
        Err(ConversationMoveError::SourceTicketInTurn)
    );
    let state = servers.0.lock().unwrap();
    assert!(state.effects.is_empty());
    assert!(state.destination.threads.is_empty());
}

#[tokio::test]
async fn transfers_only_the_selected_chat_and_replays_the_original_receipt() {
    for (proof, expected, workflow) in [
        (
            ConversationProof::PreservesTrackedWorktree,
            ConversationDelivery::TrackedWorktree,
            true,
        ),
        (
            ConversationProof::PreservesAdoptedWorktree,
            ConversationDelivery::AdoptedWorktree,
            false,
        ),
    ] {
        let servers = Fakes::new(workflow);
        let request = request();
        let destination = move_conversation(&request, proof, &servers).await.unwrap();
        assert_eq!(destination.delivery, expected);
        assert_eq!(
            move_conversation(&request, proof, &servers).await.unwrap(),
            destination
        );
        let mut altered = request.clone();
        altered.destination_mac_id = "different destination".into();
        assert_eq!(
            move_conversation(&altered, proof, &servers).await,
            Err(ConversationMoveError::RequestChanged)
        );
        let state = servers.0.lock().unwrap();
        assert_eq!(
            state.effects,
            ["claim", "code-receipted", "prepared", "settled"]
        );
        assert!(state.source.runs[SOURCE_RUN].moved);
        assert!(!state.source.runs[SIBLING_RUN].moved);
        assert_eq!(state.source.threads[SOURCE_THREAD], HISTORY);
        assert_eq!(
            state.source.departed_threads,
            HashSet::from([SOURCE_THREAD.into()])
        );
        let successor = &state.destination.runs[DESTINATION_RUN];
        assert_eq!(successor.workflow, workflow);
        assert_eq!(successor.continues.as_deref(), Some(SOURCE_RUN));
        assert_eq!(state.destination.threads[&successor.thread], HISTORY);
        assert_eq!(state.destination.runs.len(), 1);
    }
}

#[tokio::test]
async fn refusals_release_the_fence_but_known_t3_departure_keeps_it_until_settlement() {
    let servers = Fakes::new(true);
    let request = request();
    let proof = ConversationProof::PreservesTrackedWorktree;
    servers.0.lock().unwrap().refuse_git = true;
    assert_eq!(
        move_conversation(&request, proof, &servers).await,
        Err(ConversationMoveError::Code(MoveCodeError::PushFailed))
    );
    {
        let mut state = servers.0.lock().unwrap();
        assert!(!state.source.runs[SOURCE_RUN].moved);
        state.refuse_git = false;
        state.refuse_destination = true;
    }
    assert_eq!(
        move_conversation(&request, proof, &servers).await,
        Err(ConversationMoveError::DestinationUnavailable)
    );
    {
        let mut state = servers.0.lock().unwrap();
        assert!(!state.source.runs[SOURCE_RUN].moved);
        assert_eq!(state.source.threads[SOURCE_THREAD], HISTORY);
        assert!(state.destination.runs.is_empty());
        state.refuse_destination = false;
        state.settlement_error = Some(ConversationMoveError::SettlementPending);
        state.close_after_commit = true;
    }
    assert_eq!(
        move_conversation(&request, proof, &servers).await,
        Err(ConversationMoveError::SettlementPending)
    );
    {
        let state = servers.0.lock().unwrap();
        assert!(state.attempt.holding);
        assert!(!state.source.runs[SOURCE_RUN].moved);
        assert!(!state.source.runs[SIBLING_RUN].moved);
        assert!(state.source.departed_threads.contains(SOURCE_THREAD));
        assert!(!state.source.departed_threads.contains("sibling-thread"));
        assert_eq!(state.source.threads[SOURCE_THREAD], HISTORY);
        assert!(state.destination.runs.is_empty());
    }
    assert_eq!(
        move_conversation(&request, proof, &servers).await,
        Err(ConversationMoveError::SettlementPending)
    );
    assert!(move_conversation(&request, proof, &servers).await.is_ok());
    let state = servers.0.lock().unwrap();
    for step in ["code-receipted", "prepared", "settled"] {
        assert_eq!(
            state
                .effects
                .iter()
                .filter(|effect| **effect == step)
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn an_explicitly_approved_fresh_handoff_keeps_the_earlier_chat_readable() {
    let servers = Fakes::new(false);
    let request = request();
    let outcome = move_conversation(&request, ConversationProof::FreshHandoffApproved, &servers)
        .await
        .unwrap();
    assert_eq!(outcome.delivery, ConversationDelivery::FreshWithHandoff);
    let state = servers.0.lock().unwrap();
    assert_eq!(state.source.threads[SOURCE_THREAD], HISTORY);
    assert!(state.source.departed_threads.is_empty());
    let successor = &state.destination.runs[DESTINATION_RUN];
    assert_ne!(successor.thread, SOURCE_THREAD);
    assert_eq!(
        state.destination.threads[&successor.thread],
        "Earlier chat: source/thread-with-history"
    );
    assert!(!successor.workflow);
}

#[tokio::test]
async fn unexpected_settlement_error_does_not_release_a_departed_source() {
    let servers = Fakes::new(true);
    let request = request();
    let proof = ConversationProof::PreservesTrackedWorktree;
    servers.0.lock().unwrap().settlement_error = Some(ConversationMoveError::ReceiptMismatch);
    assert_eq!(
        move_conversation(&request, proof, &servers).await,
        Err(ConversationMoveError::ReceiptMismatch)
    );
    assert!(servers.0.lock().unwrap().attempt.holding);
    assert!(move_conversation(&request, proof, &servers).await.is_ok());
}

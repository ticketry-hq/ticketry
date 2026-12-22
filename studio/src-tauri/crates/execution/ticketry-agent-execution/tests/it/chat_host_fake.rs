//! A fake chat run host for agent-execution tests: readiness, each run's
//! standing, whether its end confirms and each follow-up's answer are
//! scripted; every start, end, delivery and thread rename is recorded. No
//! network.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

#[derive(Default)]
pub struct FakeChatRunHost {
    pub ready: AtomicBool,
    pub starts: Mutex<Vec<ChatStartRequest>>,
    /// Every run `end_and_confirm` was asked about, in order.
    pub ends: Mutex<Vec<String>>,
    /// Runs whose cleanup stays pending; any other run confirms.
    pub unconfirmed: Mutex<HashSet<String>>,
    /// Each run's standing; a run not listed is not this host's.
    pub standings: Mutex<HashMap<String, RunStanding>>,
    /// The next `end_and_confirm` signals `.0` on entry, then waits for `.1`.
    pub gate: Mutex<Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>>,
    /// Every follow-up asked for, as `(run, text, key)`, in order.
    pub deliveries: Mutex<Vec<(String, String, String)>>,
    /// The next follow-ups' answers, in order; once empty, `Unsupported`.
    pub answers: Mutex<VecDeque<Result<Delivery, RunHostError>>>,
    /// How many follow-ups were asked to be queued behind a busy turn
    /// rather than wait for the thread to go idle.
    pub queued: AtomicUsize,
    /// Every thread rename that landed, as `(run, title)`, in the order
    /// they landed.
    pub renames: Mutex<Vec<(String, String)>>,
    /// The next rename signals `.0` on entry, then waits for `.1` before it
    /// lands, as a rename to a slow chat server would.
    pub rename_gate: Mutex<Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>>,
    /// Whether renames fail, as a T3 that refuses the command would.
    pub refuse_renames: AtomicBool,
    /// Runs whose thread create is not accepted yet, as between a ticket
    /// launch's preparation and its accepted `thread.create`.
    pub awaiting_threads: Mutex<HashSet<String>>,
}

impl FakeChatRunHost {
    /// The requests the host was asked to start, in order.
    pub fn started(&self) -> Vec<ChatStartRequest> {
        self.starts.lock().unwrap().clone()
    }

    /// The runs the host was asked to end, in order.
    pub fn ended(&self) -> Vec<String> {
        self.ends.lock().unwrap().clone()
    }

    /// `run`'s cleanup stays pending until [`Self::confirm`].
    pub fn hold(&self, run: &str) {
        self.unconfirmed.lock().unwrap().insert(run.to_owned());
        self.set_standing(run, RunStanding::Ending);
    }

    /// Holds the next end open: returns `(entered, release)`.
    pub fn gate_next_end(&self) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let gate = (
            Arc::new(tokio::sync::Notify::new()),
            Arc::new(tokio::sync::Notify::new()),
        );
        *self.gate.lock().unwrap() = Some(gate.clone());
        gate
    }

    /// `run`'s next end confirms, and it reads Ended afterwards.
    pub fn confirm(&self, run: &str) {
        self.unconfirmed.lock().unwrap().remove(run);
    }

    /// The next follow-ups answer `answers`, in order.
    pub fn answer(&self, answers: impl IntoIterator<Item = Result<Delivery, RunHostError>>) {
        self.answers.lock().unwrap().extend(answers);
    }

    /// The keys the follow-ups were asked under, in order.
    pub fn delivery_keys(&self) -> Vec<String> {
        self.deliveries
            .lock()
            .unwrap()
            .iter()
            .map(|(_, _, key)| key.clone())
            .collect()
    }

    /// The renames asked for once at least `count` have arrived. Renames
    /// are spawned, so this waits a little for them.
    pub async fn renamed(&self, count: usize) -> Vec<(String, String)> {
        for _ in 0..200 {
            let renames = self.renames.lock().unwrap().clone();
            if renames.len() >= count {
                return renames;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        self.renames.lock().unwrap().clone()
    }

    /// Holds the next rename until the returned release is notified; the
    /// first returned notify fires once that rename has started.
    pub fn slow_next_rename(&self) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        *self.rename_gate.lock().unwrap() = Some((entered.clone(), release.clone()));
        (entered, release)
    }

    /// `run`'s thread is named but not created yet.
    pub fn await_thread(&self, run: &str) {
        self.awaiting_threads.lock().unwrap().insert(run.to_owned());
    }

    /// `run`'s thread create is accepted.
    pub fn create_thread(&self, run: &str) {
        self.awaiting_threads.lock().unwrap().remove(run);
    }

    /// `run` reads `standing` until its end is confirmed.
    pub fn set_standing(&self, run: &str, standing: RunStanding) {
        self.standings
            .lock()
            .unwrap()
            .insert(run.to_owned(), standing);
    }
}

#[async_trait]
impl LaunchPreparationParticipant for FakeChatRunHost {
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
impl RunHost for FakeChatRunHost {
    fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.starts.lock().unwrap().push(request);
        Ok(())
    }

    async fn end_and_confirm(&self, agent_run_id: &str) -> Result<(), RunHostError> {
        self.ends.lock().unwrap().push(agent_run_id.to_owned());
        if !self.is_ready() {
            return Err(RunHostError::Unavailable);
        }
        let gate = self.gate.lock().unwrap().take();
        if let Some((entered, release)) = gate {
            entered.notify_one();
            release.notified().await;
        }
        if self.unconfirmed.lock().unwrap().contains(agent_run_id) {
            return Err(RunHostError::Pending {
                message: "the thread did not go idle".to_owned(),
            });
        }
        self.set_standing(agent_run_id, RunStanding::Ended);
        Ok(())
    }

    async fn live_runs(&self, _work_item_id: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }

    async fn standing(&self, agent_run_id: &str) -> Result<RunStanding, RunHostError> {
        self.standings
            .lock()
            .unwrap()
            .get(agent_run_id)
            .copied()
            .ok_or(RunHostError::Unsupported)
    }

    async fn deliver(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        self.deliveries.lock().unwrap().push((
            agent_run_id.to_owned(),
            text.to_owned(),
            key.to_owned(),
        ));
        self.answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(RunHostError::Unsupported))
    }

    async fn queue(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        self.queued.fetch_add(1, Ordering::SeqCst);
        self.deliver(agent_run_id, text, key).await
    }

    async fn awaits_thread(&self, agent_run_id: &str) -> Result<bool, RunHostError> {
        Ok(self.awaiting_threads.lock().unwrap().contains(agent_run_id))
    }

    async fn retitle(&self, agent_run_id: &str, title: &str) -> Result<(), RunHostError> {
        let gate = self.rename_gate.lock().unwrap().take();
        if let Some((entered, release)) = gate {
            entered.notify_one();
            release.notified().await;
        }
        self.renames
            .lock()
            .unwrap()
            .push((agent_run_id.to_owned(), title.to_owned()));
        if self.refuse_renames.load(Ordering::SeqCst) {
            return Err(RunHostError::Rejected {
                message: "unknown command thread.metadata.update".to_owned(),
            });
        }
        Ok(())
    }
}

fn slot_with(ready: bool) -> (ChatHostSlot, Arc<FakeChatRunHost>) {
    let host = Arc::new(FakeChatRunHost::default());
    host.ready.store(ready, Ordering::SeqCst);
    let slot = ChatHostSlot::new();
    slot.install(host.clone());
    (slot, host)
}

/// A slot holding a Ready host that accepts ticket launches.
pub fn ready_slot() -> (ChatHostSlot, Arc<FakeChatRunHost>) {
    slot_with(true)
}

/// A slot holding a host that is not Ready.
pub fn down_slot() -> (ChatHostSlot, Arc<FakeChatRunHost>) {
    slot_with(false)
}

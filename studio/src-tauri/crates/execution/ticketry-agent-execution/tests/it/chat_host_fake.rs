//! A fake chat run host for agent-execution tests: readiness, each run's
//! standing and whether its end confirms are scripted; every start and end
//! is recorded. No network.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use ticketry_launch::{ChatHostSlot, ChatStartRequest, RunHost, RunHostError, RunStanding};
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

    /// `run`'s next end confirms, and it reads Ended afterwards.
    pub fn confirm(&self, run: &str) {
        self.unconfirmed.lock().unwrap().remove(run);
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

    async fn deliver(&self, _agent_run_id: &str, _text: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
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

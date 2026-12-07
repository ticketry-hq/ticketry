//! A fake chat run host for agent-execution tests: readiness is scripted and
//! every start is recorded with its ticket material. No network.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use ticketry_launch::{ChatHostSlot, ChatStartRequest, RunHost, RunHostError};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

#[derive(Default)]
pub struct FakeChatRunHost {
    pub ready: AtomicBool,
    pub starts: Mutex<Vec<ChatStartRequest>>,
}

impl FakeChatRunHost {
    /// The requests the host was asked to start, in order.
    pub fn started(&self) -> Vec<ChatStartRequest> {
        self.starts.lock().unwrap().clone()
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

    async fn end_and_confirm(&self, _agent_run_id: &str) -> Result<(), RunHostError> {
        Ok(())
    }

    async fn live_runs(&self, _work_item_id: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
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
#[allow(dead_code)]
pub fn down_slot() -> (ChatHostSlot, Arc<FakeChatRunHost>) {
    slot_with(false)
}

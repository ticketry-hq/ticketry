//! A chat host that knows which runs have a Ticketry MCP server registered in
//! their thread: the fixture's chat run starts registered, and a confirmed end
//! removes it, as the real host's cleanup does.

use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use ticketry_launch::{ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

pub struct RegisteredHost {
    servers: Mutex<BTreeSet<String>>,
    confirmed: Mutex<Vec<String>>,
}

impl RegisteredHost {
    pub fn with_server(agent_run_id: &str) -> Self {
        Self {
            servers: Mutex::new(BTreeSet::from([agent_run_id.to_owned()])),
            confirmed: Mutex::new(Vec::new()),
        }
    }

    pub fn has_server(&self, agent_run_id: &str) -> bool {
        self.servers.lock().unwrap().contains(agent_run_id)
    }

    pub fn confirmed(&self) -> Vec<String> {
        self.confirmed.lock().unwrap().clone()
    }
}

#[async_trait]
impl LaunchPreparationParticipant for RegisteredHost {
    async fn prepare_in(
        &self,
        _: &DatabaseTransaction,
        _: &LaunchIntent,
        _: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for RegisteredHost {
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.servers.lock().unwrap().insert(request.agent_run_id);
        Ok(())
    }
    async fn end_and_confirm(&self, agent_run_id: &str) -> Result<(), RunHostError> {
        self.servers.lock().unwrap().remove(agent_run_id);
        self.confirmed.lock().unwrap().push(agent_run_id.to_owned());
        Ok(())
    }
    async fn live_runs(&self, _: &str) -> Result<Vec<String>, RunHostError> {
        Ok(self.servers.lock().unwrap().iter().cloned().collect())
    }
    async fn standing(&self, agent_run_id: &str) -> Result<RunStanding, RunHostError> {
        Ok(if self.has_server(agent_run_id) {
            RunStanding::Live
        } else {
            RunStanding::Ended
        })
    }
    async fn deliver(&self, _: &str, _: &str, _: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

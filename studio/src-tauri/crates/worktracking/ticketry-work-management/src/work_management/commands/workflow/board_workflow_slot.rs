use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, RwLock},
};

use sea_orm::DatabaseConnection;

use super::{
    transition, transition_with_board_workflow, BoardWorkflowOutcome, BoardWorkflowRequest,
    TransitionWorkItem,
};
use crate::work_management::commands::{status_facts::WorkFactRecorder, CommandError};

type Outcome = Result<BoardWorkflowOutcome, &'static str>;
type Pending = Pin<Box<dyn Future<Output = Outcome> + Send>>;
type Sender = dyn Fn(String, BoardWorkflowRequest) -> Pending + Send + Sync;

/// Shared command sender installed by the desktop's authenticated Board owner.
#[derive(Clone, Default)]
pub struct BoardWorkflowSlot(Arc<RwLock<Option<Arc<Sender>>>>);

impl BoardWorkflowSlot {
    pub fn install<F, Fut>(&self, send: F)
    where
        F: Fn(String, BoardWorkflowRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<BoardWorkflowOutcome, &'static str>> + Send + 'static,
    {
        let mut sender = self.0.write().expect("Board Workflow sender lock");
        *sender = Some(Arc::new(move |mac, request| Box::pin(send(mac, request))));
    }

    /// Apply an authored move through the ordinary admission and commit path.
    pub async fn transition(
        &self,
        database: &DatabaseConnection,
        input: TransitionWorkItem,
        facts: Option<&WorkFactRecorder>,
    ) -> Result<String, CommandError> {
        let sender = self.0.read().expect("Board Workflow sender lock").clone();
        match sender {
            Some(send) => {
                transition_with_board_workflow(database, input, None, facts, |mac, request| {
                    send(mac, request)
                })
                .await
            }
            None => transition(database, input, facts).await,
        }
    }
}

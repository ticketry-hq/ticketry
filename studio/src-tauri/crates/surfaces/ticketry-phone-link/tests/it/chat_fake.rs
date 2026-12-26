//! A chat host whose answers a test sets, recording what it was asked.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use ticketry_launch::{
    ChatStartRequest, ConversationRead, Delivery, PersonAnswer, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

#[derive(Default)]
pub struct FakeChat {
    pub starts: Mutex<Vec<ChatStartRequest>>,
    /// The answer to each start; with none set, it starts.
    pub started: Mutex<VecDeque<Result<(), RunHostError>>>,
    /// `(run, after)` for each read.
    pub reads: Mutex<Vec<(String, Option<i64>)>>,
    pub conversations: Mutex<VecDeque<Result<ConversationRead, RunHostError>>>,
    /// `(run, text, key)` for each reply.
    pub replies: Mutex<Vec<(String, String, String)>>,
    pub deliveries: Mutex<VecDeque<Result<Delivery, RunHostError>>>,
    /// How long a reply takes to reach the chat.
    pub reply_takes: Mutex<Duration>,
    /// `(run, request, answer, key)` for each answer.
    pub answers: Mutex<Vec<(String, String, PersonAnswer, String)>>,
    pub answered: Mutex<VecDeque<Result<(), RunHostError>>>,
}

fn next<T>(scripted: &Mutex<VecDeque<Result<T, RunHostError>>>) -> Result<T, RunHostError> {
    scripted
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or(Err(RunHostError::Unsupported))
}

#[async_trait]
impl LaunchPreparationParticipant for FakeChat {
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
impl RunHost for FakeChat {
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.starts.lock().unwrap().push(request);
        self.started.lock().unwrap().pop_front().unwrap_or(Ok(()))
    }

    async fn end_and_confirm(&self, _run: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }

    async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }

    async fn standing(&self, _run: &str) -> Result<RunStanding, RunHostError> {
        Err(RunHostError::Unsupported)
    }

    async fn deliver(&self, _: &str, _: &str, _: &str) -> Result<Delivery, RunHostError> {
        panic!("a person's words go through reply, never deliver")
    }

    async fn conversation(
        &self,
        run: &str,
        after: Option<i64>,
    ) -> Result<ConversationRead, RunHostError> {
        self.reads.lock().unwrap().push((run.to_owned(), after));
        next(&self.conversations)
    }

    async fn reply(&self, run: &str, text: &str, key: &str) -> Result<Delivery, RunHostError> {
        let delay = *self.reply_takes.lock().unwrap();
        tokio::time::sleep(delay).await;
        self.replies
            .lock()
            .unwrap()
            .push((run.to_owned(), text.to_owned(), key.to_owned()));
        next(&self.deliveries)
    }

    async fn answer(
        &self,
        run: &str,
        request: &str,
        answer: PersonAnswer,
        key: &str,
    ) -> Result<(), RunHostError> {
        self.answers.lock().unwrap().push((
            run.to_owned(),
            request.to_owned(),
            answer,
            key.to_owned(),
        ));
        next(&self.answered)
    }
}

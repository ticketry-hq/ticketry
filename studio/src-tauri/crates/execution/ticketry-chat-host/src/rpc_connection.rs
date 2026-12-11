//! One WebSocket connection speaking orchestration protocol 2.
//!
//! A connection mints a fresh WebSocket ticket with the bearer, connects to
//! `/ws?orchestrationProtocol=2&wsTicket=…` (the server answers 426 without
//! the protocol parameter), and runs a reader task that routes each `Exit` to
//! its caller by request id, acknowledges every `Chunk`, answers `Ping` with
//! `Pong` and ignores `Pong`. T3 pings every 20 s, so 45 s of silence ends the
//! connection. Commands are never retried here: a retry belongs to the caller,
//! which reuses its saved command ids.
//!
//! Once the reader ends, every waiting call gets the reason it ended and every
//! later call fails at once with [`RpcError::Transport`]; nothing waits out
//! its call timeout on a dead connection.
//!
//! Errors name nothing from the connect URL; its query carries the ticket.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::{self, Message};

use crate::rpc_envelope::{ClientFrame, Exit, ExitCause, ServerFrame};
use crate::secret::{BearerToken, WsTicket};
use crate::ws_ticket::{mint_ws_ticket, TicketError, WsUrl};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RpcError {
    Transport,
    /// A typed `Fail` cause: the error's `_tag` and `message`.
    Rejected {
        tag: String,
        message: String,
    },
    /// A `Die` cause, an interruption, or a connection-level defect.
    Defect,
    Timeout,
    AuthExpired,
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport => f.write_str("the chat host connection failed"),
            Self::Rejected { tag, message } => write!(f, "the chat host refused: {tag}: {message}"),
            Self::Defect => f.write_str("the chat host could not read the command"),
            Self::Timeout => f.write_str("the chat host did not answer in time"),
            Self::AuthExpired => f.write_str("the chat host refused the session"),
        }
    }
}

impl std::error::Error for RpcError {}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RpcTiming {
    pub(crate) connect_timeout: Duration,
    pub(crate) read_timeout: Duration,
    pub(crate) call_timeout: Duration,
}

impl Default for RpcTiming {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            read_timeout: Duration::from_secs(45),
            call_timeout: Duration::from_secs(30),
        }
    }
}

/// The calls awaiting an `Exit`, and why the reader ended once it has. Both
/// sit under one lock, so a call is either drained by the reader or refused.
#[derive(Default)]
struct Waiters {
    open: HashMap<String, oneshot::Sender<Result<Value, RpcError>>>,
    ended: Option<RpcError>,
}

type Pending = Arc<Mutex<Waiters>>;

pub(crate) struct RpcConnection {
    outgoing: mpsc::UnboundedSender<Message>,
    pending: Pending,
    next_id: AtomicU64,
    timing: RpcTiming,
    tasks: [JoinHandle<()>; 2],
}

impl fmt::Debug for RpcConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RpcConnection").finish_non_exhaustive()
    }
}

fn outcome(exit: Exit) -> Result<Value, RpcError> {
    match exit {
        Exit::Success(value) => Ok(value),
        Exit::Failure(causes) => Err(causes
            .into_iter()
            .find_map(|cause| match cause {
                ExitCause::Fail(error) => Some(RpcError::Rejected {
                    tag: error["_tag"].as_str().unwrap_or("Fail").to_owned(),
                    message: error["message"].as_str().unwrap_or_default().to_owned(),
                }),
                _ => None,
            })
            .unwrap_or(RpcError::Defect)),
    }
}

fn frame_message(frame: &ClientFrame) -> Message {
    Message::Text(frame.to_json().to_string().into())
}

/// Marks the connection ended and fails every waiting call with `error`.
fn fail_all(pending: &Pending, error: RpcError) {
    let mut waiters = pending.lock().unwrap();
    waiters.ended = Some(error.clone());
    for (_, sender) in waiters.open.drain() {
        let _ = sender.send(Err(error.clone()));
    }
}

impl RpcConnection {
    pub(crate) async fn open(origin: &str, bearer: &BearerToken) -> Result<Self, RpcError> {
        Self::open_with(origin, bearer, RpcTiming::default()).await
    }

    pub(crate) async fn open_with(
        origin: &str,
        bearer: &BearerToken,
        timing: RpcTiming,
    ) -> Result<Self, RpcError> {
        let ticket = mint_ws_ticket(origin, bearer)
            .await
            .map_err(|error| match error {
                TicketError::AuthExpired => RpcError::AuthExpired,
                _ => RpcError::Transport,
            })?;
        Self::open_with_ticket(origin, ticket, timing).await
    }

    pub(crate) async fn open_with_ticket(
        origin: &str,
        ticket: WsTicket,
        timing: RpcTiming,
    ) -> Result<Self, RpcError> {
        let url = WsUrl::new(origin, ticket);
        let connect = tokio_tungstenite::connect_async(url.expose_for_connect());
        let (stream, _) = match tokio::time::timeout(timing.connect_timeout, connect).await {
            Err(_) => return Err(RpcError::Timeout),
            Ok(Err(tungstenite::Error::Http(response))) if response.status() == 401 => {
                return Err(RpcError::AuthExpired)
            }
            Ok(Err(_)) => return Err(RpcError::Transport),
            Ok(Ok(connected)) => connected,
        };
        drop(url);
        let (mut sink, mut source) = stream.split();
        let (outgoing, mut queue) = mpsc::unbounded_channel::<Message>();
        let pending: Pending = Arc::default();
        let writer = tokio::spawn(async move {
            while let Some(message) = queue.recv().await {
                if sink.send(message).await.is_err() {
                    break;
                }
            }
            let _ = sink.close().await;
        });
        let reader_pending = pending.clone();
        let replies = outgoing.clone();
        let reader = tokio::spawn(async move {
            let ended = loop {
                let message = match tokio::time::timeout(timing.read_timeout, source.next()).await {
                    Err(_) => break RpcError::Timeout,
                    Ok(None | Some(Err(_))) => break RpcError::Transport,
                    Ok(Some(Ok(message))) => message,
                };
                let Message::Text(text) = message else {
                    if matches!(message, Message::Close(_)) {
                        break RpcError::Transport;
                    }
                    continue;
                };
                match ServerFrame::decode(&text) {
                    Some(ServerFrame::Exit { request_id, exit }) => {
                        let waiter = reader_pending.lock().unwrap().open.remove(&request_id);
                        if let Some(waiter) = waiter {
                            let _ = waiter.send(outcome(exit));
                        }
                    }
                    Some(ServerFrame::Chunk { request_id, .. }) => {
                        let _ = replies.send(frame_message(&ClientFrame::Ack { request_id }));
                    }
                    Some(ServerFrame::Ping) => {
                        let _ = replies.send(frame_message(&ClientFrame::Pong));
                    }
                    Some(ServerFrame::Defect(_)) => break RpcError::Defect,
                    Some(ServerFrame::Pong | ServerFrame::Unknown(_)) | None => {}
                }
            };
            fail_all(&reader_pending, ended);
        });
        Ok(Self {
            outgoing,
            pending,
            next_id: AtomicU64::new(1),
            timing,
            tasks: [writer, reader],
        })
    }

    /// Sends one request and waits for its `Exit`.
    pub(crate) async fn call(&self, tag: &str, payload: Value) -> Result<Value, RpcError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed).to_string();
        let (sender, answer) = oneshot::channel();
        {
            let mut waiters = self.pending.lock().unwrap();
            if waiters.ended.is_some() {
                return Err(RpcError::Transport);
            }
            waiters.open.insert(id.clone(), sender);
        }
        let request = ClientFrame::Request {
            id: id.clone(),
            tag: tag.to_owned(),
            payload,
        };
        if self.outgoing.send(frame_message(&request)).is_err() {
            self.pending.lock().unwrap().open.remove(&id);
            return Err(RpcError::Transport);
        }
        match tokio::time::timeout(self.timing.call_timeout, answer).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(RpcError::Transport),
            Err(_) => {
                self.pending.lock().unwrap().open.remove(&id);
                let _ = self
                    .outgoing
                    .send(frame_message(&ClientFrame::Interrupt { request_id: id }));
                Err(RpcError::Timeout)
            }
        }
    }
}

impl Drop for RpcConnection {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

#[cfg(test)]
#[path = "rpc_connection_tests.rs"]
mod tests;

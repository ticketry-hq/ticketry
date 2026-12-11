//! A destination-issued nonce travels only over a separate T3-verified
//! connection to the claimed sending environment. Each answer is tied to the
//! original admitted stream and a single pending outbound operation.

use std::{
    collections::HashMap,
    io::{self, ErrorKind},
    sync::Mutex,
    time::Duration,
};

use futures_util::future::{select, Either};
use ring::rand::{SecureRandom, SystemRandom};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::oneshot,
};

use crate::{
    pair_identity::{read_id, valid_id, write_id, PairOperation},
    session_admission::ADMISSION_TIMEOUT,
    LinkDirection, SessionVerifiedStream, BOARD_LINK_PORTS,
};

pub(super) const PROOF_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) enum JoinRefusal {
    Enrollment = 1,
    ReturnLink = 2,
    ReturnPreviewDisabled = 3,
    ReturnFullAccess = 4,
}

impl JoinRefusal {
    pub(super) fn return_link(error: &io::Error) -> Self {
        use ticketry_chat_host::LinkedPeerError;
        match error
            .get_ref()
            .and_then(|cause| cause.downcast_ref::<LinkedPeerError>())
        {
            Some(LinkedPeerError::PreviewDisabled) => Self::ReturnPreviewDisabled,
            Some(LinkedPeerError::FullAccessRequired) => Self::ReturnFullAccess,
            _ => Self::ReturnLink,
        }
    }

    pub(super) async fn send(self, stream: &mut (impl AsyncWrite + Unpin)) {
        if stream.write_u8(self as u8).await.is_ok() {
            let _ = stream.flush().await;
        }
    }
}
const MAX_PENDING: usize = 32;
type Challenge = [u8; 32];

/// Ephemeral state shared by outbound joins and their receiving listener.
pub struct JoinAttempts {
    pub(super) local_environment_id: String,
    port: u16,
    pending: Mutex<HashMap<Challenge, PendingChallenge>>,
}

struct PendingChallenge {
    expected_environment: String,
    send: oneshot::Sender<Challenge>,
}

impl JoinAttempts {
    /// Tie the registry to this Mac's temporary listener and attached T3 host.
    pub fn new(local_environment_id: String, port: u16) -> io::Result<Self> {
        if !valid_id(local_environment_id.as_bytes()) || !BOARD_LINK_PORTS.contains(&port) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid Board join return route",
            ));
        }
        Ok(Self {
            local_environment_id,
            port,
            pending: Mutex::new(HashMap::new()),
        })
    }

    pub(super) fn require_local_environment(&self, environment: &str) -> io::Result<()> {
        if self.local_environment_id != environment {
            return Err(refused());
        }
        Ok(())
    }
}

struct PendingAttempt<'a> {
    id: Challenge,
    attempts: &'a JoinAttempts,
}

impl Drop for PendingAttempt<'_> {
    fn drop(&mut self) {
        self.attempts.pending.lock().unwrap().remove(&self.id);
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> SessionVerifiedStream<S> {
    /// Accept only a response to a pending outbound join. A temporary
    /// listener can use this while regular Board sharing is off.
    pub async fn accept_join_challenge(mut self, attempts: &JoinAttempts) -> io::Result<()> {
        tokio::time::timeout(ADMISSION_TIMEOUT, async {
            if self.read_operation().await? != PairOperation::OriginChallenge {
                return Err(refused());
            }
            accept_challenge(self, attempts).await
        })
        .await
        .map_err(|_| io::Error::new(ErrorKind::TimedOut, "Board join challenge timed out"))?
    }
}

/// Register before announcing the attempt so a fast reverse dial can deliver
/// its challenge immediately. Dropping this future removes any pending entry.
pub(super) async fn answer_sender_proof(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    attempts: &JoinAttempts,
    expected_environment: &str,
) -> io::Result<()> {
    if !valid_id(expected_environment.as_bytes()) {
        return Err(refused());
    }
    let id = random_challenge()?;
    let (send, receive) = oneshot::channel();
    {
        let mut pending = attempts.pending.lock().unwrap();
        if pending.len() >= MAX_PENDING || pending.contains_key(&id) {
            return Err(io::Error::other("Board join proof queue is full"));
        }
        pending.insert(
            id,
            PendingChallenge {
                expected_environment: expected_environment.to_owned(),
                send,
            },
        );
    }
    let _pending = PendingAttempt { id, attempts };
    stream.write_all(&id).await?;
    stream.write_u16(attempts.port).await?;
    stream.flush().await?;
    let nonce = match select(receive, Box::pin(stream.read_u8())).await {
        Either::Left((nonce, _)) => nonce.map_err(|_| refused())?,
        Either::Right((byte, _)) => return Err(refusal_error(byte?)),
    };
    stream.write_all(&nonce).await?;
    stream.flush().await
}

fn refusal_error(code: u8) -> io::Error {
    let message = match code {
        code if code == JoinRefusal::Enrollment as u8 =>
            "The other Mac refused the Board join. Check Board sharing on that Mac.",
        code if code == JoinRefusal::ReturnLink as u8 =>
            "The Board Mac could not verify the return T3 Code link. Check Full access in both directions and the Preview tunnel.",
        code if code == JoinRefusal::ReturnPreviewDisabled as u8 =>
            "Enable the Preview tunnel in T3 Code on this Mac.",
        code if code == JoinRefusal::ReturnFullAccess as u8 =>
            "In T3 Code on the other Mac, give its link back to this Mac Full access.",
        _ => return refused(),
    };
    io::Error::new(ErrorKind::PermissionDenied, message)
}

pub(super) async fn verify_sender<S, R>(
    original: &mut SessionVerifiedStream<S>,
    local_environment_id: &str,
    open_reverse: impl AsyncFnOnce(u16) -> io::Result<SessionVerifiedStream<R>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    R: AsyncRead + AsyncWrite + Unpin,
{
    let mut id = [0; 32];
    original.stream.read_exact(&mut id).await?;
    let port = original.stream.read_u16().await?;
    if !BOARD_LINK_PORTS.contains(&port) {
        return Err(refused());
    }
    let nonce = random_challenge()?;
    let mut reverse = open_reverse(port).await?;
    if !matches!(reverse.direction, LinkDirection::Dialer) {
        return Err(refused());
    }
    reverse
        .stream
        .write_u8(PairOperation::OriginChallenge as u8)
        .await?;
    reverse.stream.write_all(&id).await?;
    write_id(&mut reverse.stream, local_environment_id).await?;
    reverse.stream.write_all(&nonce).await?;
    reverse.stream.flush().await?;
    let _ = reverse.stream.shutdown().await;

    let mut returned = [0; 32];
    original.stream.read_exact(&mut returned).await?;
    if returned != nonce {
        return Err(refused());
    }
    Ok(())
}

/// This runs only after the reverse stream's own destination T3 admission and
/// opcode check. A second delivery finds no pending entry.
pub(super) async fn accept_challenge<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: SessionVerifiedStream<S>,
    attempts: &JoinAttempts,
) -> io::Result<()> {
    if !matches!(stream.direction, LinkDirection::Listener) {
        return Err(refused());
    }
    let mut id = [0; 32];
    let mut nonce = [0; 32];
    stream.stream.read_exact(&mut id).await?;
    let source_environment = read_id(&mut stream.stream).await?;
    stream.stream.read_exact(&mut nonce).await?;
    let mut pending = attempts.pending.lock().unwrap();
    if !pending
        .get(&id)
        .is_some_and(|attempt| attempt.expected_environment == source_environment)
    {
        return Err(refused());
    }
    let attempt = pending.remove(&id).ok_or_else(refused)?;
    attempt.send.send(nonce).map_err(|_| refused())
}

fn random_challenge() -> io::Result<Challenge> {
    let mut value = [0; 32];
    SystemRandom::new()
        .fill(&mut value)
        .map_err(|_| io::Error::other("Board join challenge generation failed"))?;
    Ok(value)
}

fn refused() -> io::Error {
    io::Error::new(
        ErrorKind::PermissionDenied,
        "Board join sender proof refused",
    )
}

#[cfg(test)]
#[path = "sender_proof_tests.rs"]
mod tests;

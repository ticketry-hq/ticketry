//! Establish one private pair key after the join preview and T3 admission.
//! Board membership and snapshot exchange remain the Board owner's concern.

use std::{
    io::{self, ErrorKind},
    path::Path,
};

use ring::rand::{SecureRandom, SystemRandom};
use ticketry_chat_host::LinkedPeerTunnelTickets;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::{
    join_preview::send_preview,
    pair_identity::{identity_timeout, read_id, valid_id, write_hello, write_id, PairOperation},
    peer_introduction::{exchange_key, verify_incoming},
    preview_stream::dial_admitted,
    sender_proof::{
        accept_challenge, answer_sender_proof, verify_sender, JoinRefusal, PROOF_TIMEOUT,
    },
    session_admission::ADMISSION_TIMEOUT,
    AuthenticatedBoardLink, BoardCommandConnection, BoardPeerIdentity, BoardPeerIntroduction,
    EstablishedPair, JoinAttempts, JoinPreviewPerson, LinkDirection, SessionVerifiedStream,
};

/// The operation authenticated on an admitted Board listener stream.
pub enum AcceptedBoardLink<S> {
    Enrolled(AuthenticatedBoardLink<S>),
    Commands(BoardCommandConnection<S>),
    Enrollment(AuthenticatedBoardJoin<S>),
    PreviewSent,
    OriginChallengeDelivered,
}

/// The stream for the first join exchange. The pair proof has completed, and
/// the application can now run the existing Board adoption protocol.
pub struct AuthenticatedBoardJoin<S>(AuthenticatedBoardLink<S>);

impl<S> AuthenticatedBoardJoin<S> {
    /// Transfer the proven peer identity and byte stream to the join exchange.
    pub fn into_parts(self) -> (String, S) {
        self.0.into_parts()
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> SessionVerifiedStream<S> {
    /// Select the requested operation. The backend checks sharing and T3 link
    /// eligibility before any reverse dial for preview or enrollment. The
    /// reverse ticket provider must use the claimed T3 environment through
    /// the local T3 host, and its resulting tickets are checked again here.
    pub async fn accept_request(
        self,
        data_dir: &Path,
        local_mac_id: String,
        attempts: &JoinAttempts,
        qualifies: impl AsyncFnOnce(&str, &str) -> bool,
        preview_people: impl AsyncFnOnce() -> io::Result<Vec<JoinPreviewPerson>>,
        reverse_tickets: impl AsyncFnOnce(&str) -> io::Result<LinkedPeerTunnelTickets>,
    ) -> io::Result<AcceptedBoardLink<S>> {
        self.accept_request_with_introductions(
            data_dir,
            local_mac_id,
            attempts,
            qualifies,
            preview_people,
            reverse_tickets,
            async |_| false,
        )
        .await
    }

    /// Also admit recipient-specific introductions. The eligibility callback
    /// checks sharing before any reverse dial. The introduction callback
    /// checks current issuer, recipient and candidate membership after the
    /// stored issuer key has verified the tag. Those checks must be read-only.
    pub async fn accept_request_with_introductions(
        self,
        data_dir: &Path,
        local_mac_id: String,
        attempts: &JoinAttempts,
        qualifies: impl AsyncFnOnce(&str, &str) -> bool,
        preview_people: impl AsyncFnOnce() -> io::Result<Vec<JoinPreviewPerson>>,
        reverse_tickets: impl AsyncFnOnce(&str) -> io::Result<LinkedPeerTunnelTickets>,
        allow_introduction: impl AsyncFnOnce(BoardPeerIntroduction<'_>) -> bool,
    ) -> io::Result<AcceptedBoardLink<S>> {
        self.accept_request_with_reverse_and_introductions(
            data_dir,
            local_mac_id,
            attempts,
            qualifies,
            preview_people,
            async |environment, port| {
                let tickets = reverse_tickets(environment).await?;
                if tickets.environment_id() != environment {
                    return Err(refused());
                }
                dial_admitted(tickets, port).await
            },
            allow_introduction,
        )
        .await
    }

    #[cfg(test)]
    pub(super) async fn accept_request_with_reverse<R>(
        self,
        data_dir: &Path,
        local_mac_id: String,
        attempts: &JoinAttempts,
        qualifies: impl AsyncFnOnce(&str, &str) -> bool,
        preview_people: impl AsyncFnOnce() -> io::Result<Vec<JoinPreviewPerson>>,
        reverse: impl AsyncFnOnce(&str, u16) -> io::Result<SessionVerifiedStream<R>>,
    ) -> io::Result<AcceptedBoardLink<S>>
    where
        R: AsyncRead + AsyncWrite + Unpin,
    {
        self.accept_request_with_reverse_and_introductions(
            data_dir,
            local_mac_id,
            attempts,
            qualifies,
            preview_people,
            reverse,
            async |_| false,
        )
        .await
    }

    pub(super) async fn accept_request_with_reverse_and_introductions<R>(
        mut self,
        data_dir: &Path,
        local_mac_id: String,
        attempts: &JoinAttempts,
        qualifies: impl AsyncFnOnce(&str, &str) -> bool,
        preview_people: impl AsyncFnOnce() -> io::Result<Vec<JoinPreviewPerson>>,
        reverse: impl AsyncFnOnce(&str, u16) -> io::Result<SessionVerifiedStream<R>>,
        allow_introduction: impl AsyncFnOnce(BoardPeerIntroduction<'_>) -> bool,
    ) -> io::Result<AcceptedBoardLink<S>>
    where
        R: AsyncRead + AsyncWrite + Unpin,
    {
        let operation = tokio::time::timeout(ADMISSION_TIMEOUT, self.read_operation())
            .await
            .map_err(|_| identity_timeout())??;
        if operation == PairOperation::OriginChallenge {
            tokio::time::timeout(ADMISSION_TIMEOUT, accept_challenge(self, attempts))
                .await
                .map_err(|_| identity_timeout())??;
            return Ok(AcceptedBoardLink::OriginChallengeDelivered);
        }
        let (peer, environment) = tokio::time::timeout(ADMISSION_TIMEOUT, self.read_claim())
            .await
            .map_err(|_| identity_timeout())??;
        if matches!(operation, PairOperation::Sync | PairOperation::Commands) {
            return self
                .prove_enrolled(data_dir, local_mac_id, peer, environment, operation)
                .await
                .map(|link| {
                    if operation == PairOperation::Commands {
                        AcceptedBoardLink::Commands(BoardCommandConnection(link))
                    } else {
                        AcceptedBoardLink::Enrolled(link)
                    }
                });
        }

        let pair = tokio::time::timeout(PROOF_TIMEOUT, async {
            if matches!(operation, PairOperation::Enroll | PairOperation::Introduce)
                && read_id(&mut self.stream).await? != local_mac_id
            {
                JoinRefusal::Enrollment.send(&mut self.stream).await;
                return Err(refused());
            }
            if peer == local_mac_id || !qualifies(&peer, &environment).await {
                JoinRefusal::Enrollment.send(&mut self.stream).await;
                return Err(refused());
            }
            if operation == PairOperation::Introduce {
                let recipient = BoardPeerIdentity {
                    mac_id: &local_mac_id,
                    environment_id: &attempts.local_environment_id,
                };
                let candidate = BoardPeerIdentity {
                    mac_id: &peer,
                    environment_id: &environment,
                };
                if let Err(error) = verify_incoming(
                    data_dir,
                    &mut self.stream,
                    recipient,
                    candidate,
                    allow_introduction,
                )
                .await
                {
                    JoinRefusal::Enrollment.send(&mut self.stream).await;
                    return Err(error);
                }
            }
            if let Err(error) =
                verify_sender(&mut self, &attempts.local_environment_id, async |port| {
                    reverse(&environment, port).await
                })
                .await
            {
                JoinRefusal::return_link(&error)
                    .send(&mut self.stream)
                    .await;
                return Err(error);
            }

            if operation == PairOperation::Preview {
                send_preview(&mut self.stream, &local_mac_id, preview_people().await?).await?;
                return Ok(None);
            }

            if operation == PairOperation::Introduce {
                return exchange_key(
                    data_dir,
                    &mut self.stream,
                    BoardPeerIdentity {
                        mac_id: &local_mac_id,
                        environment_id: &attempts.local_environment_id,
                    },
                    BoardPeerIdentity {
                        mac_id: &peer,
                        environment_id: &environment,
                    },
                )
                .await
                .map(Some);
            }

            let mut key = Zeroizing::new([0; 32]);
            self.stream.read_exact(&mut *key).await?;
            let pair = EstablishedPair::new(local_mac_id, peer, key)?;
            pair.store(data_dir, &environment)?;
            Ok(Some(pair))
        })
        .await
        .map_err(|_| enrollment_timeout())??;
        let Some(pair) = pair else {
            return Ok(AcceptedBoardLink::PreviewSent);
        };
        let link = pair.authenticate_operation(self, operation).await?;
        if operation == PairOperation::Introduce {
            Ok(AcceptedBoardLink::Enrolled(link))
        } else {
            Ok(AcceptedBoardLink::Enrollment(AuthenticatedBoardJoin(link)))
        }
    }
}

impl EstablishedPair {
    /// Enroll after the user approves the authenticated join preview. The
    /// Board Mac and expected destination environment come from that preview;
    /// the tickets must have been issued by the same environment.
    pub async fn enroll_preview(
        data_dir: &Path,
        local_mac_id: String,
        peer_mac_id: String,
        local_environment_id: &str,
        expected_peer_environment: &str,
        tickets: LinkedPeerTunnelTickets,
        port: u16,
        attempts: &JoinAttempts,
    ) -> io::Result<AuthenticatedBoardJoin<impl AsyncRead + AsyncWrite + Unpin>> {
        if tickets.environment_id() != expected_peer_environment {
            return Err(refused());
        }
        attempts.require_local_environment(local_environment_id)?;
        let stream = dial_admitted(tickets, port).await?;
        let pair = prepare(
            data_dir,
            local_mac_id,
            peer_mac_id,
            local_environment_id,
            expected_peer_environment,
        )?;
        offer(
            &pair,
            stream,
            local_environment_id,
            attempts,
            expected_peer_environment,
        )
        .await
    }
}

pub(super) fn prepare(
    data_dir: &Path,
    local_mac_id: String,
    peer_mac_id: String,
    local_environment_id: &str,
    peer_environment_id: &str,
) -> io::Result<EstablishedPair> {
    if [
        local_mac_id.as_str(),
        peer_mac_id.as_str(),
        local_environment_id,
        peer_environment_id,
    ]
    .iter()
    .any(|value| !valid_id(value.as_bytes()))
    {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid Board pair identity",
        ));
    }
    if let Some(pair) = EstablishedPair::load(
        data_dir,
        local_mac_id.clone(),
        peer_mac_id.clone(),
        peer_environment_id,
    )? {
        return Ok(pair);
    }

    let mut key = Zeroizing::new([0; 32]);
    SystemRandom::new()
        .fill(&mut *key)
        .map_err(|_| io::Error::other("Board pair key generation failed"))?;
    let pair = EstablishedPair::new(local_mac_id, peer_mac_id, key)?;
    match pair.store(data_dir, peer_environment_id) {
        Ok(()) => Ok(pair),
        // Another local join may have saved the key first. Offer only the
        // durable key, and keep the scope check for a different environment.
        Err(error) if error.kind() == ErrorKind::AlreadyExists => EstablishedPair::load(
            data_dir,
            pair.local_mac_id,
            pair.peer_mac_id,
            peer_environment_id,
        )?
        .ok_or(error),
        Err(error) => Err(error),
    }
}

async fn offer<S: AsyncRead + AsyncWrite + Unpin>(
    pair: &EstablishedPair,
    mut stream: SessionVerifiedStream<S>,
    local_environment_id: &str,
    attempts: &JoinAttempts,
    expected_peer_environment: &str,
) -> io::Result<AuthenticatedBoardJoin<S>> {
    if !matches!(stream.direction, LinkDirection::Dialer) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "expected a Board dialer stream",
        ));
    }
    tokio::time::timeout(PROOF_TIMEOUT, async {
        write_hello(
            &mut stream.stream,
            PairOperation::Enroll,
            &pair.local_mac_id,
            local_environment_id,
        )
        .await?;
        write_id(&mut stream.stream, &pair.peer_mac_id).await?;
        answer_sender_proof(&mut stream.stream, attempts, expected_peer_environment).await?;
        stream.stream.write_all(&*pair.key).await?;
        stream.stream.flush().await
    })
    .await
    .map_err(|_| enrollment_timeout())??;
    pair.authenticate_operation(stream, PairOperation::Enroll)
        .await
        .map(AuthenticatedBoardJoin)
}

fn refused() -> io::Error {
    io::Error::new(ErrorKind::PermissionDenied, "Board pair enrollment refused")
}

fn enrollment_timeout() -> io::Error {
    io::Error::new(ErrorKind::TimedOut, "Board join request timed out")
}

#[cfg(test)]
#[path = "pair_enrollment_tests.rs"]
mod tests;

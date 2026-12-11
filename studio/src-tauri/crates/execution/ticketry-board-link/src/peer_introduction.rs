//! Open a direct pair between already introduced Board Macs. The issuer's
//! tags bind their exact T3 identities. Each endpoint still proves its
//! current T3 session before using the new per-pair key.

use std::{
    io::{self, ErrorKind},
    path::Path,
};

use ticketry_chat_host::LinkedPeerTunnelTickets;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::{
    pair_enrollment::prepare,
    pair_identity::{read_id, write_hello, write_id, PairOperation},
    preview_stream::dial_admitted,
    sender_proof::{answer_sender_proof, PROOF_TIMEOUT},
    AuthenticatedBoardLink, BoardPeerIdentity, EstablishedPair, JoinAttempts, LinkDirection,
    SessionVerifiedStream,
};

/// A recipient-specific tag and its exact identity scope.
pub struct BoardPeerIntroduction<'a> {
    pub issuer: BoardPeerIdentity<'a>,
    pub recipient: BoardPeerIdentity<'a>,
    pub candidate: BoardPeerIdentity<'a>,
    pub tag: &'a [u8; 32],
}

impl EstablishedPair {
    /// Establish or retry one introduced connection. The caller checks
    /// Board membership for the issuer and recipient before offering.
    /// The reciprocal issuer tag proves the exact recipient to the caller.
    pub async fn enroll_introduced_peer(
        data_dir: &Path,
        introduction: BoardPeerIntroduction<'_>,
        expected_recipient_tag: &[u8; 32],
        tickets: LinkedPeerTunnelTickets,
        port: u16,
        attempts: &JoinAttempts,
    ) -> io::Result<AuthenticatedBoardLink<impl AsyncRead + AsyncWrite + Unpin>> {
        if tickets.environment_id() != introduction.recipient.environment_id {
            return Err(refused());
        }
        attempts.require_local_environment(introduction.candidate.environment_id)?;
        verify_recipient(data_dir, &introduction, expected_recipient_tag)?;
        let stream = dial_admitted(tickets, port).await?;
        offer_introduction(data_dir, introduction, stream, attempts).await
    }
}

fn verify_recipient(
    data_dir: &Path,
    introduction: &BoardPeerIntroduction<'_>,
    expected_recipient_tag: &[u8; 32],
) -> io::Result<()> {
    EstablishedPair::verify_introduction(
        data_dir,
        introduction.issuer,
        introduction.candidate,
        introduction.recipient,
        expected_recipient_tag,
    )
}

async fn offer_introduction<S: AsyncRead + AsyncWrite + Unpin>(
    data_dir: &Path,
    introduction: BoardPeerIntroduction<'_>,
    mut stream: SessionVerifiedStream<S>,
    attempts: &JoinAttempts,
) -> io::Result<AuthenticatedBoardLink<S>> {
    if !matches!(stream.direction, LinkDirection::Dialer) {
        return Err(refused());
    }
    let BoardPeerIntroduction {
        issuer,
        recipient,
        candidate,
        tag,
    } = introduction;
    let pair = tokio::time::timeout(PROOF_TIMEOUT, async {
        write_hello(
            &mut stream.stream,
            PairOperation::Introduce,
            candidate.mac_id,
            candidate.environment_id,
        )
        .await?;
        write_id(&mut stream.stream, recipient.mac_id).await?;
        write_id(&mut stream.stream, issuer.mac_id).await?;
        write_id(&mut stream.stream, issuer.environment_id).await?;
        stream.stream.write_all(tag).await?;
        answer_sender_proof(&mut stream.stream, attempts, recipient.environment_id).await?;
        exchange_key(data_dir, &mut stream.stream, candidate, recipient).await
    })
    .await
    .map_err(|_| io::Error::new(ErrorKind::TimedOut, "Board introduction timed out"))??;
    pair.authenticate_operation(stream, PairOperation::Introduce)
        .await
}

/// Either Mac can initiate using its saved offer, even after the issuer
/// goes offline. Only the smaller Board Mac ID creates the key. Independent
/// sponsors and crossed connections therefore converge at the same store.
pub(super) async fn exchange_key(
    data_dir: &Path,
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    local: BoardPeerIdentity<'_>,
    peer: BoardPeerIdentity<'_>,
) -> io::Result<EstablishedPair> {
    if local.mac_id < peer.mac_id {
        let pair = prepare(
            data_dir,
            local.mac_id.to_owned(),
            peer.mac_id.to_owned(),
            local.environment_id,
            peer.environment_id,
        )?;
        stream.write_all(&*pair.key).await?;
        stream.flush().await?;
        return Ok(pair);
    }

    let mut key = Zeroizing::new([0; 32]);
    stream.read_exact(&mut *key).await?;
    let pair = EstablishedPair::new(local.mac_id.to_owned(), peer.mac_id.to_owned(), key)?;
    pair.store(data_dir, peer.environment_id)?;
    Ok(pair)
}

pub(super) async fn verify_incoming(
    data_dir: &Path,
    stream: &mut (impl AsyncRead + Unpin),
    recipient: BoardPeerIdentity<'_>,
    candidate: BoardPeerIdentity<'_>,
    allow: impl AsyncFnOnce(BoardPeerIntroduction<'_>) -> bool,
) -> io::Result<()> {
    let issuer_mac = read_id(stream).await?;
    let issuer_environment = read_id(stream).await?;
    let mut tag = [0; 32];
    stream.read_exact(&mut tag).await?;
    let issuer = BoardPeerIdentity {
        mac_id: &issuer_mac,
        environment_id: &issuer_environment,
    };
    EstablishedPair::verify_introduction(data_dir, issuer, recipient, candidate, &tag)?;
    if !allow(BoardPeerIntroduction {
        issuer,
        recipient,
        candidate,
        tag: &tag,
    })
    .await
    {
        return Err(refused());
    }
    Ok(())
}

fn refused() -> io::Error {
    io::Error::new(ErrorKind::PermissionDenied, "Board introduction refused")
}

#[cfg(test)]
#[path = "peer_introduction_tests.rs"]
mod tests;

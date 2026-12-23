use std::{
    io::{self, ErrorKind},
    path::Path,
    time::Duration,
};

use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::{
    pair_identity::PairOperation, pair_store, AuthenticatedBoardLink, LinkDirection,
    SessionVerifiedStream,
};

const PROTOCOL: &[u8; 22] = b"ticketry-board-link-v1";
const CHALLENGE_LEN: usize = 32;
const PROOF_LEN: usize = 32;
const MAX_MAC_ID_LEN: usize = 128;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// The local and peer Board Mac IDs and the enrolled 256-bit random pair key.
pub struct EstablishedPair {
    pub(super) local_mac_id: String,
    pub(super) peer_mac_id: String,
    pub(super) key: Zeroizing<[u8; 32]>,
}

impl EstablishedPair {
    /// Load an existing enrollment's IDs and key. Enrollment owns key generation
    /// and storage.
    pub fn new(
        local_mac_id: String,
        peer_mac_id: String,
        key: Zeroizing<[u8; 32]>,
    ) -> io::Result<Self> {
        if local_mac_id.is_empty()
            || peer_mac_id.is_empty()
            || local_mac_id.len() > MAX_MAC_ID_LEN
            || peer_mac_id.len() > MAX_MAC_ID_LEN
            || local_mac_id == peer_mac_id
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid Board Mac identities",
            ));
        }
        Ok(Self {
            local_mac_id,
            peer_mac_id,
            key,
        })
    }

    /// Load the key bound to these Board Macs and the verified T3 peer.
    pub fn load(
        data_dir: &Path,
        local_mac_id: String,
        peer_mac_id: String,
        peer_environment_id: &str,
    ) -> io::Result<Option<Self>> {
        pair_store::load(data_dir, &local_mac_id, &peer_mac_id, peer_environment_id)?
            .map(|key| Self::new(local_mac_id, peer_mac_id, key))
            .transpose()
    }

    /// Discover the enrolled T3 environment for two Board Mac identities.
    /// A missing pair or legacy record without a stored environment returns
    /// `None`. Opening a link still requires the verified T3 peer and pair proof.
    pub fn peer_environment(
        data_dir: &Path,
        local_mac_id: &str,
        peer_mac_id: &str,
    ) -> io::Result<Option<String>> {
        pair_store::peer_environment(data_dir, local_mac_id, peer_mac_id)
    }

    /// Remember a newly enrolled pair. Attempts to replace its key are refused.
    pub fn store(&self, data_dir: &Path, peer_environment_id: &str) -> io::Result<()> {
        pair_store::store(
            data_dir,
            &self.local_mac_id,
            &self.peer_mac_id,
            peer_environment_id,
            &self.key,
        )
    }

    /// Consume the admitted stream. Failure or cancellation drops it without
    /// exposing a Board link to the caller.
    pub async fn authenticate<S>(
        &self,
        verified: SessionVerifiedStream<S>,
    ) -> io::Result<AuthenticatedBoardLink<S>>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        self.authenticate_operation(verified, PairOperation::Sync)
            .await
    }

    pub(super) async fn authenticate_operation<S>(
        &self,
        verified: SessionVerifiedStream<S>,
        operation: PairOperation,
    ) -> io::Result<AuthenticatedBoardLink<S>>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        self.authenticate_within(verified, operation, HANDSHAKE_TIMEOUT)
            .await
    }

    async fn authenticate_within<S>(
        &self,
        mut verified: SessionVerifiedStream<S>,
        operation: PairOperation,
        limit: Duration,
    ) -> io::Result<AuthenticatedBoardLink<S>>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        tokio::time::timeout(
            limit,
            self.prove(&mut verified.stream, verified.direction, operation),
        )
        .await
        .map_err(|_| io::Error::new(ErrorKind::TimedOut, "Board pair proof timed out"))??;
        Ok(AuthenticatedBoardLink {
            stream: verified.stream,
            peer_mac_id: self.peer_mac_id.clone(),
        })
    }

    async fn prove<S>(
        &self,
        stream: &mut S,
        direction: LinkDirection,
        operation: PairOperation,
    ) -> io::Result<()>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let mut local_challenge = [0; CHALLENGE_LEN];
        SystemRandom::new()
            .fill(&mut local_challenge)
            .map_err(|_| io::Error::other("Board pair challenge generation failed"))?;

        let mut hello = [0; PROTOCOL.len() + CHALLENGE_LEN];
        hello[..PROTOCOL.len()].copy_from_slice(PROTOCOL);
        hello[PROTOCOL.len()..].copy_from_slice(&local_challenge);

        let mut peer_hello = [0; PROTOCOL.len() + CHALLENGE_LEN];
        match direction {
            LinkDirection::Dialer => {
                write_frame(stream, &hello).await?;
                stream.read_exact(&mut peer_hello).await?;
                check_protocol(&peer_hello)?;
            }
            LinkDirection::Listener => {
                stream.read_exact(&mut peer_hello).await?;
                check_protocol(&peer_hello)?;
                write_frame(stream, &hello).await?;
            }
        }
        let peer_challenge = &peer_hello[PROTOCOL.len()..];
        let mut transcript = match direction {
            LinkDirection::Dialer => transcript(
                operation,
                &self.local_mac_id,
                &self.peer_mac_id,
                &local_challenge,
                peer_challenge,
            ),
            LinkDirection::Listener => transcript(
                operation,
                &self.peer_mac_id,
                &self.local_mac_id,
                peer_challenge,
                &local_challenge,
            ),
        };
        let key = hmac::Key::new(hmac::HMAC_SHA256, &*self.key);
        let mut received_proof = [0; PROOF_LEN];
        match direction {
            LinkDirection::Dialer => {
                write_frame(stream, hmac::sign(&key, &transcript).as_ref()).await?;
                stream.read_exact(&mut received_proof).await?;
                transcript[PROTOCOL.len()] = b'L';
                check_proof(&key, &transcript, &received_proof)
            }
            LinkDirection::Listener => {
                stream.read_exact(&mut received_proof).await?;
                check_proof(&key, &transcript, &received_proof)?;
                transcript[PROTOCOL.len()] = b'L';
                write_frame(stream, hmac::sign(&key, &transcript).as_ref()).await
            }
        }
    }
}

fn transcript(
    operation: PairOperation,
    dialer_mac_id: &str,
    listener_mac_id: &str,
    dialer_challenge: &[u8],
    listener_challenge: &[u8],
) -> Vec<u8> {
    let mut message = Vec::with_capacity(
        PROTOCOL.len() + 3 + dialer_mac_id.len() + listener_mac_id.len() + 2 * CHALLENGE_LEN + 1,
    );
    message.extend_from_slice(PROTOCOL);
    message.push(b'D');
    message.push(operation as u8);
    message.push(dialer_mac_id.len() as u8);
    message.extend_from_slice(dialer_mac_id.as_bytes());
    message.push(listener_mac_id.len() as u8);
    message.extend_from_slice(listener_mac_id.as_bytes());
    message.extend_from_slice(dialer_challenge);
    message.extend_from_slice(listener_challenge);
    message
}

fn check_protocol(hello: &[u8]) -> io::Result<()> {
    if hello.starts_with(PROTOCOL) {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid Board link protocol",
        ))
    }
}

fn check_proof(key: &hmac::Key, transcript: &[u8], proof: &[u8; PROOF_LEN]) -> io::Result<()> {
    hmac::verify(key, transcript, proof)
        .map_err(|_| io::Error::new(ErrorKind::PermissionDenied, "Board pair proof refused"))
}

async fn write_frame<S: AsyncWrite + Unpin>(stream: &mut S, frame: &[u8]) -> io::Result<()> {
    stream.write_all(frame).await?;
    stream.flush().await
}

#[cfg(test)]
#[path = "handshake_tests.rs"]
mod tests;

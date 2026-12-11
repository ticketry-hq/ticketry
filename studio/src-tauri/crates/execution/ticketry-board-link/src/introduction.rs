//! Pair-authenticated introductions for active Board Macs. This only signs
//! and checks an identity claim. The link owner checks current membership
//! and the candidate's direct T3 session before using a claim.

use std::{
    io::{self, ErrorKind},
    path::Path,
};

use ring::hmac;

use crate::{pair_identity::valid_id, pair_store, EstablishedPair};

const DOMAIN: &[u8] = b"ticketry-board-pair-introduction-v1";

/// A Board Mac and the exact T3 environment it uses for this introduction.
#[derive(Clone, Copy)]
pub struct BoardPeerIdentity<'a> {
    pub mac_id: &'a str,
    pub environment_id: &'a str,
}

impl EstablishedPair {
    /// Issue a recipient-specific introduction after authenticating the
    /// candidate and confirming its active Board membership. The issuer must
    /// already have separate enrolled keys for the recipient and candidate.
    /// The resulting tag can travel in a private message while the issuer
    /// is offline.
    pub fn issue_introduction(
        data_directory: &Path,
        issuer: BoardPeerIdentity<'_>,
        recipient: BoardPeerIdentity<'_>,
        candidate: BoardPeerIdentity<'_>,
    ) -> io::Result<[u8; 32]> {
        let message = transcript(issuer, recipient, candidate)?;
        // Confirm the claimed candidate environment against the issuer's
        // existing private enrollment. A replicated label is insufficient.
        if pair_store::load(
            data_directory,
            issuer.mac_id,
            candidate.mac_id,
            candidate.environment_id,
        )?
        .is_none()
        {
            return Err(refused());
        }
        let key = introduction_key(data_directory, issuer, recipient)?;
        let mut token = [0; 32];
        token.copy_from_slice(hmac::sign(&key, &message).as_ref());
        Ok(token)
    }

    /// Verify the issuer's tag using the recipient's enrolled issuer key.
    /// Supply the recipient's local Board/T3 identity and the independently
    /// expected candidate. This verifies an introduction, not a live session
    /// or permission to replace an existing pair.
    pub fn verify_introduction(
        data_directory: &Path,
        issuer: BoardPeerIdentity<'_>,
        recipient: BoardPeerIdentity<'_>,
        expected_candidate: BoardPeerIdentity<'_>,
        token: &[u8; 32],
    ) -> io::Result<()> {
        let message = transcript(issuer, recipient, expected_candidate)?;
        let key = introduction_key(data_directory, recipient, issuer)?;
        hmac::verify(&key, &message, token).map_err(|_| refused())
    }
}

fn introduction_key(
    data_directory: &Path,
    local: BoardPeerIdentity<'_>,
    peer: BoardPeerIdentity<'_>,
) -> io::Result<hmac::Key> {
    let key = pair_store::load(
        data_directory,
        local.mac_id,
        peer.mac_id,
        peer.environment_id,
    )?
    .ok_or_else(refused)?;
    Ok(hmac::Key::new(hmac::HMAC_SHA256, &*key))
}

fn transcript(
    issuer: BoardPeerIdentity<'_>,
    recipient: BoardPeerIdentity<'_>,
    candidate: BoardPeerIdentity<'_>,
) -> io::Result<Vec<u8>> {
    let participants = [issuer, recipient, candidate];
    for (index, participant) in participants.iter().enumerate() {
        if !valid_id(participant.mac_id.as_bytes())
            || !valid_id(participant.environment_id.as_bytes())
            || participants[..index].iter().any(|previous| {
                previous.mac_id == participant.mac_id
                    || previous.environment_id == participant.environment_id
            })
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid Board introduction identities",
            ));
        }
    }

    // Fixed role order and byte lengths prevent a field or role boundary
    // from being reinterpreted. The domain differs from every link proof.
    let mut message = Vec::from(DOMAIN);
    for participant in participants {
        for identity in [participant.mac_id, participant.environment_id] {
            message.push(identity.len() as u8);
            message.extend_from_slice(identity.as_bytes());
        }
    }
    Ok(message)
}

fn refused() -> io::Error {
    io::Error::new(ErrorKind::PermissionDenied, "Board introduction refused")
}

#[cfg(test)]
#[path = "introduction_tests.rs"]
mod tests;

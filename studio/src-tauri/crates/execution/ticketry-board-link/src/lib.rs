//! A loopback Board link over T3 Preview. The receiving Mac checks the fresh
//! destination T3 session. Enrolled Macs then prove their pair key on the same
//! authenticated stream before exchanging Board data.

mod commands;
mod handshake;
mod introduction;
mod join_preview;
mod listener;
mod pair_enrollment;
mod pair_identity;
mod pair_store;
mod peer_introduction;
mod preview_stream;
mod sender_proof;
#[cfg(test)]
mod sender_proof_test_support;
mod session_admission;

pub use commands::BoardCommandConnection;
pub use handshake::EstablishedPair;
pub use introduction::BoardPeerIdentity;
pub use join_preview::{JoinPreview, JoinPreviewPerson};
pub use listener::{BoardListener, PendingBoardAdmission, BOARD_LINK_PORTS};
pub use pair_enrollment::{AcceptedBoardLink, AuthenticatedBoardJoin};
pub use peer_introduction::BoardPeerIntroduction;
pub use sender_proof::JoinAttempts;

/// Direction of the connection being authenticated.
#[derive(Clone, Copy)]
pub enum LinkDirection {
    Dialer,
    Listener,
}

/// A single stream admitted by the transport adapter's fresh session check.
/// Ownership prevents the same admission from being reused for another stream.
///
/// ```compile_fail
/// use ticketry_board_link::{LinkDirection, SessionVerifiedStream};
///
/// let (stream, _) = tokio::io::duplex(64);
/// let _ = SessionVerifiedStream {
///     stream,
///     direction: LinkDirection::Listener,
/// };
/// ```
pub struct SessionVerifiedStream<S> {
    stream: S,
    direction: LinkDirection,
}

/// A Board link admitted by both the transport check and the pair handshake.
pub struct AuthenticatedBoardLink<S> {
    stream: S,
    peer_mac_id: String,
}

impl<S> AuthenticatedBoardLink<S> {
    pub fn peer_mac_id(&self) -> &str {
        &self.peer_mac_id
    }

    /// Transfer the authenticated peer identity with the stream for Board sync.
    pub fn into_parts(self) -> (String, S) {
        (self.peer_mac_id, self.stream)
    }
}

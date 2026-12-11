//! Plain reasons for a Board join the other Mac could not take.
//!
//! The transport reports T3 Code and tunnel faults. Settings shows this text
//! as the join error, so the two cases a person can act on get one sentence
//! each: the other Mac can't be reached, or it is not sharing its board.
//! Local work that holds the join back reaches Settings as its typed reason.

use std::io::{self, ErrorKind};

use ticketry_chat_host::LinkedPeerError;
use ticketry_work_management::BoardJoinError;

pub(super) const UNREACHABLE: &str =
    "Ticketry can’t reach the other Mac. Check that it is awake and Ticketry is open there, then try again.";
pub(super) const NOT_SHARING: &str =
    "The other Mac isn’t sharing its board right now. Open Ticketry there and turn on Board sharing, then try again.";

/// The reason Settings shows for a failed join preview or enrollment.
pub(super) fn join_refusal(error: io::Error) -> String {
    let peer = error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<LinkedPeerError>());
    match peer {
        Some(
            LinkedPeerError::Unreachable
            | LinkedPeerError::TunnelFailed
            | LinkedPeerError::TunnelTimedOut,
        ) => UNREACHABLE.to_owned(),
        Some(LinkedPeerError::NoBoardListener) => NOT_SHARING.to_owned(),
        Some(_) => error.to_string(),
        None if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::NotConnected) => {
            UNREACHABLE.to_owned()
        }
        None => error.to_string(),
    }
}

/// The reason Settings shows when this Mac could not take the other Mac's
/// board. Local work that must finish first reads as its plain sentence; a
/// database fault keeps its own text.
pub(super) fn join_failure(error: BoardJoinError) -> String {
    match error {
        BoardJoinError::Refused(refusal) => refusal.reason().to_owned(),
        BoardJoinError::Database(error) => error.to_string(),
    }
}

#[cfg(test)]
#[path = "board_join_refusal_tests.rs"]
mod tests;

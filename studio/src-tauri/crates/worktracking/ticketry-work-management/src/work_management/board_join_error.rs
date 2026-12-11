//! Why a Board join did not replace this Mac's board.
//!
//! A join that waits for local work is refused with a typed reason, so the
//! command boundary can show its plain sentence. Database faults keep their
//! own type and text.

use std::{error::Error, fmt};

use sea_orm::DbErr;

/// Local work that must finish before this Mac can join a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardJoinRefusal {
    /// An agent run on this Mac has not ended.
    LiveRun,
    /// A run cleanup, launch effect, chat move, workspace operation or merge
    /// turn on this Mac is still pending.
    PendingWork,
}

impl BoardJoinRefusal {
    /// The sentence Settings shows for this refusal.
    pub fn reason(self) -> &'static str {
        match self {
            Self::LiveRun => "End live runs on this Mac before joining a board.",
            Self::PendingWork => {
                "Wait for this Mac's pending run or workspace actions before joining a board."
            }
        }
    }
}

impl fmt::Display for BoardJoinRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.reason())
    }
}

/// The failure of [`join_shared_board`](crate::join_shared_board).
#[derive(Debug)]
pub enum BoardJoinError {
    /// The join waits for local work; the board is unchanged.
    Refused(BoardJoinRefusal),
    /// The join failed in the database; the board is unchanged.
    Database(DbErr),
}

impl fmt::Display for BoardJoinError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(formatter),
            Self::Database(error) => error.fmt(formatter),
        }
    }
}

impl Error for BoardJoinError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Refused(_) => None,
            Self::Database(error) => Some(error),
        }
    }
}

impl From<DbErr> for BoardJoinError {
    fn from(error: DbErr) -> Self {
        Self::Database(error)
    }
}

impl From<BoardJoinRefusal> for BoardJoinError {
    fn from(refusal: BoardJoinRefusal) -> Self {
        Self::Refused(refusal)
    }
}

//! Small values the [`crate::RunHost`] seam answers with.

/// Where a run stands in its host. Only `Ended` lets a later run take the
/// Work Item's place: `Ending` means the end is recorded but cleanup is not
/// confirmed, and `Unknown` means the host cannot say now (it is down, or
/// none is installed).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunStanding {
    Live,
    Ending,
    Ended,
    Unknown,
}

impl RunStanding {
    /// True only when the run has ended and its host confirmed the cleanup.
    pub fn is_ended(self) -> bool {
        self == Self::Ended
    }
}

/// What became of a keyed follow-up. A key names one delivery for good: a
/// second call with the same key answers from the first one's record and
/// never sends again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    /// The host accepted the message.
    Sent,
    /// The message is journaled but its answer is not known yet (a lost
    /// reply, or an earlier call still sending); recovery settles it.
    InFlight,
    /// The host refused the message; the key stays spent.
    Rejected,
}

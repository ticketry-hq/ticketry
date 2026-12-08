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

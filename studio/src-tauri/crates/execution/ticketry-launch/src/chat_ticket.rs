//! The ticket material a chat start needs beyond a Conversation's.
//!
//! It carries no credential: the chat host mints the run's grant itself, so
//! nothing secret crosses the seam.

use ticketry_settings::LaunchAccount;

/// What a ticket launch adds to a [`crate::ChatStartRequest`]. Built by
/// ticketry-terminal's `prepare_chat_ticket` from the launch decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatTicket {
    /// The Work Item's key, such as `CODING-42`, for the thread title.
    pub key: String,
    /// The workflow state the run launched for, for the thread title.
    pub state_name: String,
    /// The task worktree's branch, which the thread is created on.
    pub branch: String,
    /// The launch decision's reasoning level, when it names one.
    pub reasoning: Option<String>,
    /// The T3 account the launch chose; none takes the first that is on.
    pub account: Option<LaunchAccount>,
    /// The repository root that owns the worktree: one T3 project each.
    pub repository_root: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_ticket_compares_by_value() {
        let ticket = ChatTicket {
            key: "CODING-1".into(),
            state_name: "Build".into(),
            branch: "wt/CODING-1".into(),
            reasoning: Some("low".into()),
            account: None,
            repository_root: "/repo".into(),
        };
        assert_eq!(ticket.clone(), ticket);
        assert!(format!("{ticket:?}").contains("CODING-1"));
    }
}

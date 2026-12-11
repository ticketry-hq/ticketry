//! The state groups that close a ticket.

/// A ticket in one of these groups is finished or dropped. No run stays live
/// there (closed-ticket reconciliation ends them) and none may start
/// (`ticket_closed`).
pub const CLOSED_STATE_GROUPS: [&str; 2] = ["completed", "cancelled"];

/// Whether a state group closes its tickets.
pub fn is_closed_state_group(group: &str) -> bool {
    CLOSED_STATE_GROUPS.contains(&group)
}

#[cfg(test)]
mod tests {
    use super::is_closed_state_group;

    #[test]
    fn only_completed_and_cancelled_close_a_ticket() {
        for group in ["completed", "cancelled"] {
            assert!(is_closed_state_group(group));
        }
        for group in ["backlog", "unstarted", "started", ""] {
            assert!(!is_closed_state_group(group));
        }
    }
}

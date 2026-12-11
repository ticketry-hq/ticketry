//! The switch-pending flag (plan D17): set while the saved chat-server mode
//! differs from the mode this launch runs on, cleared when the person
//! switches back. Held in memory and shared between the desktop's commands
//! and the installed chat host; no launch path reads `server-mode.json`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A shared flag; clones see the same value.
#[derive(Clone, Debug, Default)]
pub struct SwitchPending(Arc<AtomicBool>);

impl SwitchPending {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, pending: bool) {
        self.0.store(pending, Ordering::Release);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use ticketry_launch::{ChatHostSlot, RunHostError};

    use super::*;
    use crate::test_chat_fake::ChatFixture;

    /// Legacy plan D17: once the desktop's flag is set, the chat
    /// host refuses new chats and ticket launches; clearing it restores both.
    #[tokio::test]
    async fn a_legacy_pending_switch_refuses_new_chats_until_cleared() {
        let fixture = ChatFixture::start_with(|database| {
            Some(crate::run_grant::TicketRunAuthority {
                run_authority: ticketry_runs::RunAuthority::new(database),
                operations: Vec::new(),
                hook_runner: "/hook".into(),
                data_directory: "/data".into(),
            })
        })
        .await;
        fixture.host.names.set();
        let flag = SwitchPending::new();
        fixture.host.follow_switch(flag.clone());
        let slot = ChatHostSlot::new();
        slot.install(fixture.host.clone());
        assert!(slot.accepts_ticket_launches());
        assert!(slot.ready_for_new_chat().is_ok());

        flag.set(true);
        assert!(!slot.accepts_ticket_launches());
        assert_eq!(
            slot.ready_for_new_chat().err(),
            Some(RunHostError::Unavailable)
        );

        flag.set(false);
        assert!(slot.accepts_ticket_launches());
        assert!(slot.ready_for_new_chat().is_ok());
    }
}

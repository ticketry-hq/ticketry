//! The hosts a launch can use, composed once per runtime.
//!
//! Terminals are always present. The chat slot starts empty: the desktop (or
//! the development adapter) installs a chat host once it has one, and every
//! clone of the slot, including the one in the schema data, sees it. This
//! crate never names a chat-host type.

use std::sync::Arc;

use sea_orm::DatabaseConnection;
use ticketry_launch::{ChatHostSlot, RunHosts};

/// The runtime's hosts, plus the chat slot handed back to the caller.
pub(crate) fn compose(database: &DatabaseConnection) -> (RunHosts, ChatHostSlot) {
    let chat = ChatHostSlot::new();
    let hosts = RunHosts {
        terminal: Arc::new(ticketry_terminal::TerminalRunHost::new(database.clone())),
        chat: chat.clone(),
    };
    (hosts, chat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn run_hosts_start_with_an_empty_chat_slot_shared_with_the_caller() {
        let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let (hosts, slot) = compose(&database);
        assert!(!slot.is_ready());
        assert!(hosts.chat.host().is_none());
        assert!(hosts.terminal.preparation_participant().is_err());
    }
}

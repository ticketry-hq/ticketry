//! Safe ticket-shaped projections for active taskless Instant conversations.
//!
//! Launch material stays private because it contains filesystem context and
//! agent instructions. This capability publishes only a title derived from
//! the user's request plus the existing Agent Run identity and start time.

#[cfg(test)]
#[path = "../../../../../../tests/common/chat_run_fixture.rs"]
mod chat_test_store;
mod end;
mod graphql;
mod operation_registry;
mod outside_activity;
mod query;
mod thread_title;
mod title;
mod update;

use seaography::CustomOutputType;
use serde::Serialize;

pub use query::{InstantRunTicketQuery, INSTANT_RUN_TICKET_LIMIT};
pub use thread_title::InstantRunTicketTitleService;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, CustomOutputType)]
pub struct InstantRunTicket {
    pub agent_run_id: String,
    pub title: String,
    pub user_title: Option<String>,
    pub started_at: String,
}

pub fn register_graphql(builder: seaography::Builder) -> seaography::Builder {
    operation_registry::assert_complete();
    graphql::register(builder)
}

pub(crate) fn register_title_update(builder: seaography::Builder) -> seaography::Builder {
    update::register(builder)
}

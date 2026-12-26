//! Safe ticket-shaped projections for active taskless Instant conversations.
//!
//! Launch material stays private because it contains filesystem context and
//! agent instructions. This capability publishes only a title derived from
//! the user's request plus the existing Agent Run identity and start time,
//! and the chat facts the page needs for a run on the chat host: its host,
//! thread, how and when it ended, activity outside Ticketry and whether a
//! person closed it. Ended chat runs are listed too, so a chat stays
//! reachable after its run ends; closed ones are listed flagged, only to be
//! counted.

#[cfg(test)]
#[path = "../../../../../../tests/common/chat_run_fixture.rs"]
mod chat_test_store;
mod close;
mod end;
mod graphql;
mod operation_registry;
mod outside_activity;
mod query;
mod rename;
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
    /// The module the Conversation belongs to, so a project-wide list can say
    /// where each row lives.
    pub module_id: String,
    /// The provider's slug: an ended chat has no live run left to ask.
    pub agent: Option<String>,
    pub title: String,
    pub user_title: Option<String>,
    pub started_at: String,
    /// `terminal` or `t3_thread`.
    pub host: String,
    /// The chat host's thread; only a `t3_thread` run has one.
    pub t3_thread_id: Option<String>,
    pub ended_at: Option<String>,
    /// `agent_runs.status` once the run has ended (`exited`, `lost`,
    /// `terminated` or `failed`); null while it is live.
    pub end_kind: Option<String>,
    /// A turn started on the chat host after the run ended.
    pub outside_activity_at: Option<String>,
    /// A person closed this chat. Closed rows are listed only so the page
    /// can count them in "N ended today"; rows, tabs and restoration ignore
    /// them.
    pub closed_at: Option<String>,
}

pub fn register_graphql(builder: seaography::Builder) -> seaography::Builder {
    operation_registry::assert_complete();
    graphql::register(builder)
}

pub(crate) fn register_title_update(builder: seaography::Builder) -> seaography::Builder {
    update::register(builder)
}

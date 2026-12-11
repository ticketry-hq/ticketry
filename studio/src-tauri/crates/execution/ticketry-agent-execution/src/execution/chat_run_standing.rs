//! A chat run's standing as replacement and Graph Run claims both read it,
//! so the two always agree (ADR 0016).
//!
//! With a chat host installed, the host answers: Ended only once the end is
//! recorded and its cleanup confirmed (D-14). An ended run it cannot answer
//! for reads Ending, never Unknown: the end stands, only its cleanup is
//! unconfirmed.
//!
//! With no chat host installed (the chat gate closed, no or invalid chat
//! host configuration, a build that is not macOS), Ticketry's own row
//! decides. A run it recorded as ended counts as Ended: there is no host to
//! wait for. A live one is Unknown, and callers refuse
//! `chat_host_unavailable` until a person ends it, which needs no host.
//! Accepted risk: an adopted sidecar left from an earlier session may still
//! run an ended run's turn; its cleanup row stays pending and the drain
//! finishes it once a host is installed.

use ticketry_entities::agent_run;
use ticketry_launch::{ChatHostSlot, RunStanding};

/// The standing of chat run `run` through `chat`, decided as above.
pub(crate) async fn chat_run_standing(chat: &ChatHostSlot, run: &agent_run::Model) -> RunStanding {
    let ended = run.ended_at.is_some();
    if chat.host().is_none() {
        return if ended {
            RunStanding::Ended
        } else {
            RunStanding::Unknown
        };
    }
    match chat.standing(&run.id).await {
        RunStanding::Unknown if ended => RunStanding::Ending,
        standing => standing,
    }
}

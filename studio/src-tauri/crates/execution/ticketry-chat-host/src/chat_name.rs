//! The name a Conversation's T3 thread has.
//!
//! Codex names no thread that T3 runs: T3 makes the title and hands it to
//! Codex, so T3's title is the source and the native Codex thread only repeats
//! it. T3 makes one from the first message when the launch asks for it, as its
//! own clients do; else a thread keeps the title it was launched with.

use std::time::Duration;

use ticketry_launch::{provider_contract, Provider, RunHostError};
use tokio::time::{sleep, Instant};

use crate::chat_endpoint::ChatEndpoint;
use crate::launch_service::ChatRunHost;
use crate::snapshot_request::fetch_snapshot;
use crate::thread_snapshot::{SnapshotRead, SnapshotThread};

/// The title every Conversation is launched with, which is no name.
pub(crate) const UNNAMED_CHAT: &str = "Ticketry chat";
/// T3 makes the title beside the first turn, and a short turn ends first. The
/// callers ask when a run moves on, so a title on its way is waited for.
const LONGEST_WAIT: Duration = Duration::from_secs(8);
const NEXT_LOOK: Duration = Duration::from_millis(500);

/// Whether a launch asks T3 for a title. Only Codex conversations show one;
/// for the others it would spend a model call on nothing.
pub(crate) fn generates_name(provider: &str) -> bool {
    provider == provider_contract(Provider::Codex).slug
}

impl ChatRunHost {
    pub(crate) async fn read_chat_name(
        &self,
        agent_run_id: &str,
    ) -> Result<Option<String>, RunHostError> {
        let endpoint = self.checked_endpoint().await?;
        let thread_id = self.thread_on(&endpoint, agent_run_id).await?;
        let give_up = Instant::now() + LONGEST_WAIT;
        loop {
            // The title is on the thread itself, so no history is needed.
            let read = fetch_snapshot(
                endpoint.origin(),
                &endpoint.bearer_token(),
                &thread_id,
                i64::MAX,
            )
            .await;
            let SnapshotRead::Present(snapshot) = read else {
                return Err(RunHostError::Unavailable);
            };
            let thread = snapshot.projection.thread;
            let name = name_of(&thread);
            if name.is_some() || thread.title_regeneration.is_none() || Instant::now() >= give_up {
                return Ok(name);
            }
            sleep(NEXT_LOOK).await;
        }
    }
}

fn name_of(thread: &SnapshotThread) -> Option<String> {
    let title = thread.title.as_deref()?.trim();
    (!title.is_empty() && title != UNNAMED_CHAT).then(|| title.to_owned())
}

#[cfg(test)]
#[path = "chat_name_tests.rs"]
mod tests;

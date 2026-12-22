//! At most one thread rename in flight per chat run; the latest title wins
//! (CDN-3654).
//!
//! A rename opens its own connection to the chat host and may take tens of
//! seconds against a slow attached server, while automation passes run
//! about every 5 s. Renames of one run sent side by side could land out of
//! order and leave an older state in the title. So a run's renames go one
//! after another: a rename asked for while one of the run's renames is in
//! flight is held, a later one replaces it, and when the send in flight
//! finishes the held title is sent. Titles of different runs go side by
//! side. Every send is best-effort, as before: its outcome is ignored and a
//! failed send still lets the held title go. One gap remains: a send whose
//! 30 s call timeout fires after the command went out may still be applied
//! by the server after the held title lands.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ticketry_launch::RunHost;

/// Each run with a rename in flight, and the title held for it, if any;
/// clones share them.
#[derive(Clone, Default)]
pub(crate) struct RetitleSends {
    in_flight: Arc<Mutex<HashMap<String, Option<String>>>>,
}

impl RetitleSends {
    /// Asks `host` to rename `agent_run_id`'s thread to `title`, after any
    /// rename of the run already in flight; nothing waits on it.
    pub(crate) fn send(&self, host: Arc<dyn RunHost>, agent_run_id: String, title: String) {
        {
            let mut in_flight = self.in_flight.lock().expect("retitle sends poisoned");
            if let Some(held) = in_flight.get_mut(&agent_run_id) {
                *held = Some(title);
                return;
            }
            in_flight.insert(agent_run_id.clone(), None);
        }
        let in_flight = Arc::clone(&self.in_flight);
        tokio::spawn(async move {
            let mut title = title;
            loop {
                // The host logs a failure with the run and thread ids.
                let _ = host.retitle(&agent_run_id, &title).await;
                let mut in_flight = in_flight.lock().expect("retitle sends poisoned");
                match in_flight.get_mut(&agent_run_id).and_then(Option::take) {
                    Some(next) => title = next,
                    None => {
                        in_flight.remove(&agent_run_id);
                        return;
                    }
                }
            }
        });
    }
}

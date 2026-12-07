//! Giving a ticket launch its run server: open a settings connection (D-3),
//! mint the run's grant, then register the server under the run's name.
//! Shared by the sender and by recovery's re-registration, so both settle
//! the same way.
//!
//! A grant refused for an ended or unknown run settles the launch for the
//! run's end, but only once the run row says it ended; any other grant
//! failure sends nothing and leaves the effect for a later pass. A
//! registration T3 refuses fails the launch `chat_server_rejected`, which
//! ends the run (D-16: revocation is the end plus server removal), and
//! records the run's cleanup so the drain removes a server an earlier
//! attempt registered.

use ticketry_launch::RunHostError;

use super::TicketSend;
use crate::launch_send::{pending, storage};
use crate::launch_settlement::record_cleanup;
use crate::run_grant::{issue_grant, TicketRunAuthority};
use crate::run_servers::register;
use crate::run_threads::has_ended;

/// What giving the launch its server came to.
pub(crate) enum ServerStep {
    Registered,
    /// The run ended: the launch is settled `run_ended_before_launch`.
    RunEnded(RunHostError),
    /// T3 refused the server: the launch failed and the run's cleanup is
    /// recorded.
    Refused(RunHostError),
    /// No grant for a run still live: nothing was sent and the leased
    /// effect is left for a later pass.
    NoGrant(RunHostError),
}

impl TicketSend<'_> {
    pub(crate) async fn register_server(
        &self,
        authority: &TicketRunAuthority,
    ) -> Result<ServerStep, RunHostError> {
        // The settings connection first, so a host that cannot give one
        // leaves no grant behind.
        let settings = match self.host.access.settings_connection(self.endpoint).await {
            Ok(settings) => settings,
            Err(message) => return Ok(ServerStep::NoGrant(pending(message))),
        };
        let grant = match issue_grant(authority, self.agent_run_id()).await {
            Ok(grant) => grant,
            Err(RunHostError::Rejected { message }) => {
                settings.close().await;
                let ended = has_ended(&self.host.database, self.agent_run_id())
                    .await
                    .map_err(storage)?;
                return Ok(if ended {
                    ServerStep::RunEnded(self.ended(false).await?)
                } else {
                    ServerStep::NoGrant(pending(message))
                });
            }
            Err(error) => {
                settings.close().await;
                return Ok(ServerStep::NoGrant(error));
            }
        };
        let spec = authority.server_spec(self.agent_run_id());
        let registered = register(
            &settings.connection,
            &self.host.database,
            &self.server,
            &spec,
            &grant,
        )
        .await;
        settings.close().await;
        drop(grant);
        match registered {
            Ok(()) => Ok(ServerStep::Registered),
            Err(RunHostError::Rejected { message }) => {
                let refused = self.refuse("chat_server_rejected", message).await;
                if matches!(refused, RunHostError::Rejected { .. }) {
                    record_cleanup(&self.host.database, self.agent_run_id()).await?;
                }
                Ok(ServerStep::Refused(refused))
            }
            Err(other) => Err(other),
        }
    }
}

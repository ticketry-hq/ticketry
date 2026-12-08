//! Where a chat view gets its origin, sign-in token, thread and thread standing.
//!
//! [`ChatEndpoint`] has two implementations: [`SupervisedEndpoint`], published
//! by the supervisor while its sidecar is Ready, and the Phase 1
//! [`DevEndpoint`], used only when no supervised host is configured. Callers
//! hold `Arc<dyn ChatEndpoint>` and never branch on the source.
//!
//! The bearer is reachable only inside this crate: `bearer()` lives on a sealed
//! supertrait in a private module, so other crates can neither call nor
//! implement it, and [`BearerToken`] is never re-exported.

use std::fmt;

use async_trait::async_trait;

use crate::dev_endpoint::{DevEndpoint, PublicChatEndpoint};
use crate::host_config::ChatHostConfig;
use crate::pairing::{argv_command, run_pairing_command, PairingError, PairingToken};
use crate::run_threads::RunThread;
use crate::secret::BearerToken;
use crate::sidecar_process::t3_command;
use crate::thread_snapshot::{standing_with_bearer, ThreadStanding};

mod sealed {
    use crate::secret::BearerToken;

    /// The bearer behind an endpoint; `None` when it cannot be read now.
    pub trait EndpointBearer {
        fn bearer(&self) -> Option<BearerToken>;
    }
}

/// One chat host as a chat view sees it.
#[async_trait]
pub trait ChatEndpoint: sealed::EndpointBearer + Send + Sync + fmt::Debug {
    /// The sidecar origin, without a trailing slash.
    fn origin(&self) -> &str;

    fn environment_id(&self) -> &str;

    /// What a page may know: no bearer, no command.
    fn public_view(&self) -> PublicChatEndpoint;

    /// The thread hosting `agent_run_id` as this endpoint sees it: its
    /// thread, none, or a thread on another chat server's environment.
    async fn thread_for_run(&self, agent_run_id: &str) -> Result<RunThread, ThreadLookupError>;

    /// A one-time sign-in token for a chat view's URL fragment.
    async fn mint_pairing_token(&self) -> Result<PairingToken, PairingError>;

    /// The route path of a thread on this host: `/<environment>/<thread>`.
    fn thread_path(&self, thread_id: &str) -> String {
        format!("/{}/{}", self.environment_id(), thread_id)
    }

    /// True when `url` is on this host's origin.
    fn is_on_origin(&self, url: &str) -> bool {
        url_on_origin(self.origin(), url)
    }

    /// The thread's standing, read with the endpoint's bearer.
    async fn thread_standing(&self, thread_id: &str) -> ThreadStanding {
        match self.bearer() {
            Some(bearer) => {
                standing_with_bearer(self.origin(), bearer.expose_for_header(), thread_id).await
            }
            None => ThreadStanding::Unreachable,
        }
    }
}

/// The run store could not be read, so the run's thread is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadLookupError;

impl fmt::Display for ThreadLookupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the run could not be read")
    }
}

impl std::error::Error for ThreadLookupError {}

pub(crate) fn url_on_origin(origin: &str, url: &str) -> bool {
    url == origin
        || url.strip_prefix(origin).is_some_and(|rest| {
            rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#')
        })
}

/// The supervised sidecar while it is Ready: its origin, its environment and
/// the session the supervisor issued. Replaced, never mutated, when the session
/// is re-issued or the sidecar restarts.
pub struct SupervisedEndpoint {
    origin: String,
    environment_id: String,
    session_id: String,
    bearer: BearerToken,
    config: ChatHostConfig,
}

impl SupervisedEndpoint {
    pub(crate) fn new(
        config: ChatHostConfig,
        environment_id: String,
        session_id: String,
        bearer: BearerToken,
    ) -> Self {
        Self {
            origin: config.origin(),
            environment_id,
            session_id,
            bearer,
            config,
        }
    }

    pub(crate) fn session_id(&self) -> &str {
        &self.session_id
    }

    /// The issued bearer, for this crate's own HTTP and WebSocket calls.
    pub(crate) fn bearer_token(&self) -> BearerToken {
        self.bearer.clone()
    }
}

impl fmt::Debug for SupervisedEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SupervisedEndpoint")
            .field("origin", &self.origin)
            .field("environment_id", &self.environment_id)
            .finish_non_exhaustive()
    }
}

impl sealed::EndpointBearer for SupervisedEndpoint {
    fn bearer(&self) -> Option<BearerToken> {
        Some(self.bearer.clone())
    }
}

#[async_trait]
impl ChatEndpoint for SupervisedEndpoint {
    fn origin(&self) -> &str {
        &self.origin
    }

    fn environment_id(&self) -> &str {
        &self.environment_id
    }

    fn public_view(&self) -> PublicChatEndpoint {
        PublicChatEndpoint {
            origin: self.origin.clone(),
            environment_id: self.environment_id.clone(),
            threads: Default::default(),
        }
    }

    /// The run row's thread (`agent_runs.t3_thread_id`) for a chat run
    /// launched in this host's environment. A terminal run or a configuration
    /// without a run store has none; a run row that cannot be read is an error.
    async fn thread_for_run(&self, agent_run_id: &str) -> Result<RunThread, ThreadLookupError> {
        let Some(database) = self.config.run_store() else {
            return Ok(RunThread::NoThread);
        };
        crate::run_threads::thread_for_run(database, &self.environment_id, agent_run_id)
            .await
            .map_err(|_| ThreadLookupError)
    }

    /// `t3 auth pairing create --json` against this profile's T3 home. (`t3
    /// pair` prints a QR code and is not used.)
    async fn mint_pairing_token(&self) -> Result<PairingToken, PairingError> {
        let command = t3_command(
            &self.config,
            &[
                "auth",
                "pairing",
                "create",
                "--json",
                "--ttl",
                "5m",
                "--label",
                "ticketry-chat",
            ],
        );
        run_pairing_command(command).await
    }
}

impl sealed::EndpointBearer for DevEndpoint {
    /// Read from the development file's token file on each call.
    fn bearer(&self) -> Option<BearerToken> {
        let text = std::fs::read_to_string(self.bearer_token_file()).ok()?;
        let token = text.trim();
        (!token.is_empty()).then(|| BearerToken::new(token.to_owned()))
    }
}

#[async_trait]
impl ChatEndpoint for DevEndpoint {
    fn origin(&self) -> &str {
        DevEndpoint::origin(self)
    }

    fn environment_id(&self) -> &str {
        DevEndpoint::environment_id(self)
    }

    fn public_view(&self) -> PublicChatEndpoint {
        DevEndpoint::public_view(self)
    }

    async fn thread_for_run(&self, agent_run_id: &str) -> Result<RunThread, ThreadLookupError> {
        Ok(DevEndpoint::thread_for_run(self, agent_run_id)
            .map_or(RunThread::NoThread, |thread| RunThread::Thread(thread.to_owned())))
    }

    async fn mint_pairing_token(&self) -> Result<PairingToken, PairingError> {
        run_pairing_command(argv_command(self.pairing_command())?).await
    }
}

#[cfg(test)]
#[path = "chat_endpoint_tests.rs"]
mod tests;

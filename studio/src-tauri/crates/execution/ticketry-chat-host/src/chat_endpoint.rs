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
use std::time::Duration;

use async_trait::async_trait;
use sea_orm::DatabaseConnection;

use crate::dev_endpoint::{DevEndpoint, PublicChatEndpoint};
use crate::host_config::ChatHostConfig;
use crate::pairing::{PairingError, PairingToken, argv_command, run_pairing_command};
use crate::rest_state::RestState;
use crate::run_threads::RunThread;
use crate::secret::BearerToken;
use crate::sidecar_process::t3_command;
use crate::snapshot_request::standing_with_bearer;
use crate::thread_snapshot::ThreadStanding;

pub(crate) mod sealed {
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

    /// The port of a canonical numeric IPv4 loopback HTTP origin.
    fn loopback_http_port(&self) -> Option<u16> {
        let origin = self.origin();
        origin
            .strip_prefix("http://127.0.0.1:")
            .and_then(|port| port.parse::<u16>().ok())
            .filter(|port| *port != 0 && origin == format!("http://127.0.0.1:{port}"))
    }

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

/// The HTTP call's failure as the pairing errors a view already shows.
fn pairing_error(error: crate::attached_auth_http::AuthCallError) -> PairingError {
    use crate::attached_auth_http::AuthCallError;
    match error {
        AuthCallError::Transport => PairingError::CouldNotStart,
        AuthCallError::Unauthorized => PairingError::Failed { status: Some(401) },
        AuthCallError::Refused { status } => PairingError::Failed {
            status: Some(i32::from(status)),
        },
        AuthCallError::Unreadable => PairingError::Unreadable,
    }
}

/// What a chat view's token may do: load a thread and send to it (G5).
pub(crate) const CHAT_VIEW_SCOPES: [&str; 2] = ["orchestration:read", "orchestration:operate"];

pub(crate) fn url_on_origin(origin: &str, url: &str) -> bool {
    url == origin
        || url.strip_prefix(origin).is_some_and(|rest| {
            rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#')
        })
}

/// Where a chat view's one-time sign-in token comes from.
#[derive(Clone, Debug)]
enum PairingSource {
    /// `t3 auth pairing create` against the built-in server's own home.
    Command(ChatHostConfig),
    /// `POST /api/auth/pairing-token` with the root sign-in, labelled
    /// `ticketry-chat-<tag>` (D-81).
    Http { label: String },
}

/// A Ready chat host's endpoint: its origin, its environment and the bearer
/// Ticketry signs in with. The built-in sidecar's carries the session the
/// supervisor issued; the attached server's carries the root sign-in, which
/// Ticketry never revokes. Replaced, never mutated, when the session is
/// re-issued, the sidecar restarts or a new link is saved.
pub struct SupervisedEndpoint {
    origin: String,
    environment_id: String,
    session_id: Option<String>,
    bearer: BearerToken,
    run_store: Option<DatabaseConnection>,
    pairing: PairingSource,
    /// Whether the sidecar behind this endpoint is resting.
    rest: RestState,
}

impl SupervisedEndpoint {
    /// The built-in sidecar's endpoint.
    pub(crate) fn new(
        config: ChatHostConfig,
        environment_id: String,
        session_id: String,
        bearer: BearerToken,
    ) -> Self {
        Self {
            origin: config.origin(),
            environment_id,
            session_id: Some(session_id),
            bearer,
            run_store: config.run_store().cloned(),
            pairing: PairingSource::Command(config),
            rest: RestState::running(),
        }
    }

    /// Follows the supervisor's sidecar through its rests.
    pub(crate) fn following(mut self, rest: RestState) -> Self {
        self.rest = rest;
        self
    }

    /// Keeps the sidecar from resting for `time`, for a caller that reads it
    /// with one short call after another.
    pub(crate) fn need_for(&self, time: Duration) {
        self.rest.need_for(time);
    }

    /// The user's own server's endpoint, signed in with the root bearer.
    pub(crate) fn attached(
        origin: String,
        environment_id: String,
        bearer: BearerToken,
        run_store: Option<DatabaseConnection>,
        tag: &str,
    ) -> Self {
        Self {
            origin,
            environment_id,
            session_id: None,
            bearer,
            run_store,
            pairing: PairingSource::Http {
                label: format!("ticketry-chat-{tag}"),
            },
            rest: RestState::running(),
        }
    }

    /// Verify the attached origin's public identity immediately before a
    /// credentialed operation. A healthy poll can predate a port replacement.
    /// The built-in sidecar is Ticketry's own; it is only woken when it rests.
    pub(crate) async fn environment_is_current(&self) -> bool {
        if !matches!(&self.pairing, PairingSource::Http { .. }) {
            return self.rest.awake().await;
        }
        matches!(
            crate::attached_auth_http::read_descriptor(&self.origin).await,
            crate::attached_auth_http::DescriptorRead::Answered(descriptor)
                if descriptor.environment_id == self.environment_id
                    && descriptor.orchestration_protocol_version == crate::pin::T3_PIN.protocol
        )
    }

    /// The supervisor-issued session, which it revokes; `None` on the
    /// attached server.
    pub(crate) fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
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
        let Some(database) = &self.run_store else {
            return Ok(RunThread::NoThread);
        };
        crate::run_threads::thread_for_run(database, &self.environment_id, agent_run_id)
            .await
            .map_err(|_| ThreadLookupError)
    }

    async fn thread_standing(&self, thread_id: &str) -> ThreadStanding {
        if !self.environment_is_current().await {
            return ThreadStanding::Unreachable;
        }
        standing_with_bearer(&self.origin, self.bearer.expose_for_header(), thread_id).await
    }

    /// Built-in: `t3 auth pairing create --json` against this profile's T3
    /// home (`t3 pair` prints a QR code and is not used). Attached: the HTTP
    /// pairing-token call with the root sign-in.
    async fn mint_pairing_token(&self) -> Result<PairingToken, PairingError> {
        let config = match &self.pairing {
            PairingSource::Command(config) => config,
            PairingSource::Http { label } => {
                if !self.environment_is_current().await {
                    return Err(PairingError::CouldNotStart);
                }
                return crate::attached_auth_http::mint_pairing_token(
                    &self.origin,
                    &self.bearer,
                    label,
                    &CHAT_VIEW_SCOPES,
                )
                .await
                .map_err(pairing_error);
            }
        };
        let command = t3_command(
            config,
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
        Ok(
            DevEndpoint::thread_for_run(self, agent_run_id).map_or(RunThread::NoThread, |thread| {
                RunThread::Thread(thread.to_owned())
            }),
        )
    }

    async fn mint_pairing_token(&self) -> Result<PairingToken, PairingError> {
        run_pairing_command(argv_command(self.pairing_command())?).await
    }
}

#[cfg(test)]
#[path = "chat_endpoint_tests.rs"]
mod tests;

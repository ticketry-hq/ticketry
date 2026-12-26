//! How the launch and recovery code reach the chat host: through the
//! supervisor of the built-in server, through the attached host of the
//! user's own server, or through one fixed endpoint in unit tests.

use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

use crate::attached_host::AttachedHost;
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::host_status::ChatHostStatus;
use crate::rest_state::SidecarInUse;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_server_names::RunServerNames;
use crate::secret::BearerToken;
use crate::supervisor::ChatHostSupervisor;

#[derive(Clone)]
pub(crate) enum HostAccess {
    Supervised(Arc<ChatHostSupervisor>),
    Attached(Arc<AttachedHost>),
    #[cfg(test)]
    Fixed(Arc<Mutex<FixedHost>>),
}

/// A test host: Ready unless the test takes it down, on one endpoint and
/// Ready epoch the test sets.
#[cfg(test)]
pub(crate) struct FixedHost {
    pub(crate) endpoint: Arc<SupervisedEndpoint>,
    pub(crate) ready_epoch: u64,
    pub(crate) down: bool,
    pub(crate) resting: bool,
    pub(crate) names: RunServerNames,
}

impl HostAccess {
    /// How this host names its run servers (plan D13): the built-in server
    /// is Ticketry's alone; on the user's own server names carry this
    /// install's tag.
    pub(crate) fn run_server_names(&self) -> RunServerNames {
        match self {
            Self::Supervised(_) => RunServerNames::BuiltIn,
            Self::Attached(host) => host.run_server_names(),
            #[cfg(test)]
            Self::Fixed(host) => host.lock().unwrap().names.clone(),
        }
    }

    /// A launch, watch, cleanup or settings connection was refused with the
    /// current sign-in. The attached host then shows `signInExpired` until a
    /// new link replaces it; the supervisor re-issues its own sessions, so
    /// this changes nothing for the built-in server.
    pub(crate) fn report_auth_expired(&self, refused: &BearerToken) {
        if let Self::Attached(host) = self {
            host.report_auth_expired(refused);
        }
    }

    /// A command connection to `endpoint` with its bearer; a refused
    /// sign-in is reported (see [`Self::report_auth_expired`]).
    pub(crate) async fn open_connection(
        &self,
        endpoint: &SupervisedEndpoint,
    ) -> Result<RpcConnection, RpcError> {
        if !endpoint.environment_is_current().await {
            return Err(RpcError::Transport);
        }
        let bearer = endpoint.bearer_token();
        let opened = RpcConnection::open(endpoint.origin(), &bearer).await;
        if matches!(opened, Err(RpcError::AuthExpired)) {
            self.report_auth_expired(&bearer);
        }
        opened
    }

    pub(crate) fn built_in_environment(&self) -> Option<String> {
        if let Self::Supervised(supervisor) = self {
            supervisor.config().home_environment_id()
        } else {
            None
        }
    }

    /// True while the host can take a command now.
    pub(crate) fn is_ready(&self) -> bool {
        match self {
            Self::Supervised(supervisor) => {
                supervisor.status() == ChatHostStatus::Ready && supervisor.endpoint().is_some()
            }
            Self::Attached(host) => {
                host.status() == ChatHostStatus::Ready && host.endpoint().is_some()
            }
            #[cfg(test)]
            Self::Fixed(host) => !host.lock().unwrap().down,
        }
    }

    /// True while the built-in sidecar is stopped for want of use. Nothing in
    /// T3 can change then. The user's own server is never stopped.
    pub(crate) fn is_resting(&self) -> bool {
        match self {
            Self::Supervised(supervisor) => supervisor.is_resting(),
            Self::Attached(_) => false,
            #[cfg(test)]
            Self::Fixed(host) => host.lock().unwrap().resting,
        }
    }

    /// Keeps the built-in sidecar from resting until the returned value is
    /// dropped. The user's own server never rests.
    pub(crate) fn use_sidecar(&self) -> Option<SidecarInUse> {
        match self {
            Self::Supervised(supervisor) => Some(supervisor.use_sidecar()),
            Self::Attached(_) => None,
            #[cfg(test)]
            Self::Fixed(_) => None,
        }
    }

    /// The Ready host's endpoint, if any.
    pub(crate) fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        match self {
            Self::Supervised(supervisor) => supervisor.endpoint(),
            Self::Attached(host) => host.endpoint(),
            #[cfg(test)]
            Self::Fixed(host) => Some(host.lock().unwrap().endpoint.clone()),
        }
    }

    /// How many times the host has become Ready: a watcher that sees a new
    /// count runs recovery even if it never saw the host leave Ready.
    pub(crate) fn ready_epoch(&self) -> u64 {
        match self {
            Self::Supervised(supervisor) => supervisor.ready_epoch(),
            Self::Attached(host) => host.ready_epoch(),
            #[cfg(test)]
            Self::Fixed(host) => host.lock().unwrap().ready_epoch,
        }
    }
}

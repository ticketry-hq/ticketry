//! How the launch and recovery code reach the chat host: through the
//! supervisor in every build, or through one fixed endpoint in unit tests.

use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_status::ChatHostStatus;
use crate::run_server_names::RunServerNames;
use crate::supervisor::ChatHostSupervisor;

#[derive(Clone)]
pub(crate) enum HostAccess {
    Supervised(Arc<ChatHostSupervisor>),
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
    pub(crate) names: RunServerNames,
}

impl HostAccess {
    /// How this host names its run servers (plan D13): the built-in server
    /// is Ticketry's alone.
    pub(crate) fn run_server_names(&self) -> RunServerNames {
        match self {
            Self::Supervised(_) => RunServerNames::BuiltIn,
            #[cfg(test)]
            Self::Fixed(host) => host.lock().unwrap().names.clone(),
        }
    }

    /// True while the host can take a command now.
    pub(crate) fn is_ready(&self) -> bool {
        match self {
            Self::Supervised(supervisor) => {
                supervisor.status() == ChatHostStatus::Ready && supervisor.endpoint().is_some()
            }
            #[cfg(test)]
            Self::Fixed(host) => !host.lock().unwrap().down,
        }
    }

    /// The Ready host's endpoint, if any.
    pub(crate) fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        match self {
            Self::Supervised(supervisor) => supervisor.endpoint(),
            #[cfg(test)]
            Self::Fixed(host) => Some(host.lock().unwrap().endpoint.clone()),
        }
    }

    /// How many times the host has become Ready: a watcher that sees a new
    /// count runs recovery even if it never saw the host leave Ready.
    pub(crate) fn ready_epoch(&self) -> u64 {
        match self {
            Self::Supervised(supervisor) => supervisor.ready_epoch(),
            #[cfg(test)]
            Self::Fixed(host) => host.lock().unwrap().ready_epoch,
        }
    }
}

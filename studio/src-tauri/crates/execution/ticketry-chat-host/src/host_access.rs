//! How the launch and recovery code reach the chat host: through the
//! supervisor in every build, or through one fixed endpoint in unit tests.

use std::sync::Arc;

use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_status::ChatHostStatus;
use crate::supervisor::ChatHostSupervisor;

#[derive(Clone)]
pub(crate) enum HostAccess {
    Supervised(Arc<ChatHostSupervisor>),
    #[cfg(test)]
    Fixed(Arc<SupervisedEndpoint>),
}

impl HostAccess {
    /// True while the host can take a command now.
    pub(crate) fn is_ready(&self) -> bool {
        match self {
            Self::Supervised(supervisor) => {
                supervisor.status() == ChatHostStatus::Ready && supervisor.endpoint().is_some()
            }
            #[cfg(test)]
            Self::Fixed(_) => true,
        }
    }

    /// The Ready host's endpoint, if any.
    pub(crate) fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        match self {
            Self::Supervised(supervisor) => supervisor.endpoint(),
            #[cfg(test)]
            Self::Fixed(endpoint) => Some(endpoint.clone()),
        }
    }
}

//! The one door the desktop uses for phone pairing.
//!
//! [`PhoneAccess`] holds the supervised host's own configuration, so every
//! call targets the sidecar's T3 home, and runs each CLI call through the
//! bounded runner in `auth_session`. It mints a pairing link for a phone and
//! hands back only its QR image, tells whether that link is still open,
//! withdraws it, lists and revokes the phones paired through Ticketry, keeps
//! the route to the phone, checks an address, and reads T3 Connect status.
//! It does not check whether the host is Ready: the desktop command does.
//! No error carries the CLI's output.

use std::fmt;
use std::path::PathBuf;

use crate::auth_session::AuthError;
use crate::host_config::ChatHostConfig;
use crate::phone_address_check::{check_phone_address, PhoneAddressCheck};
use crate::phone_devices::{list_phone_devices, revoke_phone_device, PhoneDevice};
use crate::phone_pairing::{
    mint_phone_pairing, pairing_still_open, withdraw_phone_pairing, PhonePairing,
};
use crate::phone_route::{load_phone_route, save_phone_route, PhoneRoute};
use crate::t3_connect_status::{read_connect_status, T3ConnectStatus};

/// The label of every phone link Ticketry mints, and so of every phone session.
pub(crate) const PHONE_LABEL: &str = "ticketry-phone";

/// Phone pairing for the supervised host. Obtained from
/// `ChatHostSupervisor::phone_access`.
#[derive(Clone, Debug)]
pub struct PhoneAccess {
    config: ChatHostConfig,
}

/// Why a phone call did not answer. Never carries the CLI's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhoneAccessError {
    CouldNotStart,
    TimedOut,
    Failed {
        status: Option<i32>,
    },
    Unreadable,
    /// This sidecar's own descriptor could not be read.
    HostNotServing,
    /// No address is saved.
    AddressMissing,
    /// The address answers as another server, not T3, or another protocol.
    AddressNotUsable,
    /// The route file does not parse.
    RouteUnreadable,
    /// The route file could not be written.
    RouteNotSaved,
    /// The typed address was refused: empty, scheme, host, loopback or path.
    InvalidAddress(&'static str),
}

impl PhoneAccessError {
    /// The stable camelCase code the desktop sends over IPC.
    pub fn code(&self) -> String {
        match self {
            Self::CouldNotStart => "couldNotStart".to_owned(),
            Self::TimedOut => "timedOut".to_owned(),
            Self::Failed { .. } => "failed".to_owned(),
            Self::Unreadable => "unreadable".to_owned(),
            Self::HostNotServing => "hostNotReady".to_owned(),
            Self::AddressMissing => "addressMissing".to_owned(),
            Self::AddressNotUsable => "addressNotUsable".to_owned(),
            Self::RouteUnreadable => "routeUnreadable".to_owned(),
            Self::RouteNotSaved => "routeNotSaved".to_owned(),
            Self::InvalidAddress(why) => format!("invalidAddress.{why}"),
        }
    }
}

impl From<AuthError> for PhoneAccessError {
    fn from(error: AuthError) -> Self {
        match error {
            AuthError::CouldNotStart => Self::CouldNotStart,
            AuthError::TimedOut => Self::TimedOut,
            AuthError::Failed { status } => Self::Failed { status },
            AuthError::Unreadable => Self::Unreadable,
        }
    }
}

impl fmt::Display for PhoneAccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CouldNotStart => f.write_str("the t3 command could not be started"),
            Self::TimedOut => f.write_str("the t3 command did not finish in 15 s"),
            Self::Failed { status: Some(code) } => {
                write!(f, "the t3 command exited with status {code}")
            }
            Self::Failed { status: None } => f.write_str("the t3 command was stopped"),
            Self::Unreadable => f.write_str("the t3 command printed nothing readable"),
            Self::HostNotServing => f.write_str("the chat host is not serving"),
            Self::AddressMissing => f.write_str("no phone address is saved"),
            Self::AddressNotUsable => f.write_str("the phone address does not reach this host"),
            Self::RouteUnreadable => f.write_str("the saved phone route could not be read"),
            Self::RouteNotSaved => f.write_str("the phone route could not be saved"),
            Self::InvalidAddress(why) => write!(f, "the phone address was refused ({why})"),
        }
    }
}

impl std::error::Error for PhoneAccessError {}

impl PhoneAccess {
    pub(crate) fn for_config(config: ChatHostConfig) -> Self {
        Self { config }
    }

    /// Mints a 5-minute phone link for `origin` and returns its QR image.
    pub async fn mint_pairing(&self, origin: &str) -> Result<PhonePairing, PhoneAccessError> {
        mint_phone_pairing(&self.config, origin).await
    }

    /// Whether the link `id` is still listed: not used, withdrawn or expired.
    pub async fn pairing_still_open(&self, id: &str) -> Result<bool, PhoneAccessError> {
        pairing_still_open(&self.config, id).await
    }

    /// Withdraws the link `id`. A link already used or expired counts as done.
    pub async fn withdraw_pairing(&self, id: &str) -> Result<(), PhoneAccessError> {
        withdraw_phone_pairing(&self.config, id).await
    }

    /// The phones paired through Ticketry, newest first.
    pub async fn list_devices(&self) -> Result<Vec<PhoneDevice>, PhoneAccessError> {
        list_phone_devices(&self.config).await
    }

    /// Revokes one paired phone: `true` when revoked, `false` when it was not
    /// listed (already gone).
    pub async fn revoke_device(&self, session_id: &str) -> Result<bool, PhoneAccessError> {
        revoke_phone_device(&self.config, session_id).await
    }

    /// The saved route; `NotSet` when none was saved.
    pub async fn load_route(&self) -> Result<PhoneRoute, PhoneAccessError> {
        load_phone_route(&self.config).await
    }

    /// Validates and saves `route`, returning what was stored.
    pub async fn save_route(&self, route: PhoneRoute) -> Result<PhoneRoute, PhoneAccessError> {
        save_phone_route(&self.config, route).await
    }

    /// Whether `origin` reaches this host from this Mac.
    pub async fn check_address(&self, origin: &str) -> Result<PhoneAddressCheck, PhoneAccessError> {
        check_phone_address(&self.config, origin).await
    }

    /// This T3 home's T3 Connect link, read only.
    pub async fn connect_status(&self) -> Result<T3ConnectStatus, PhoneAccessError> {
        read_connect_status(&self.config).await
    }

    /// The pinned executable's absolute path and the T3 home, for the steps
    /// the panel shows to run the CLI by hand.
    pub fn cli_hint(&self) -> (PathBuf, PathBuf) {
        (
            self.config.executable().to_path_buf(),
            self.config.t3_home(),
        )
    }
}

#[cfg(test)]
#[path = "phone_access_tests.rs"]
mod tests;

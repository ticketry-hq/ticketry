//! Connecting to the user's own T3 Code server with a pasted pairing link,
//! in one order (D-80): parse the link; read the descriptor at
//! `127.0.0.1:<port>` with no credential; refuse another protocol; ask the
//! caller's guard about the environment (plan D17) before the one-time code
//! is spent; exchange the code; require the scopes Ticketry uses.
//!
//! Nothing here writes a file or changes the mode; the caller saves the
//! returned record. No refusal carries the code or the bearer.

use std::fmt;
use std::future::Future;

use chrono::Utc;

use crate::attached_auth_http::{AuthCallError, DescriptorRead, exchange_code, read_descriptor};
use crate::attached_server_record::{AttachedConnection, AttachedServerRecord};
use crate::pairing_link::{LinkRefusal, parse_pairing_link};
use crate::pin::T3_PIN;

/// The scopes Ticketry needs from the root sign-in: run servers
/// (`settings:write`, `providers:manage`), threads (`orchestration:*`) and
/// chat-view tokens (`access:write`). A default link carries all of them.
pub const REQUIRED_SCOPES: [&str; 5] = [
    "orchestration:read",
    "orchestration:operate",
    "settings:write",
    "providers:manage",
    "access:write",
];

/// Why connecting did not finish. Carries no credential.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectRefusal {
    NotAPairingLink,
    NoPort,
    /// Nothing answered at the link's port on this Mac.
    NotAnswering,
    /// Something answered, but not with a T3 descriptor.
    NotT3,
    /// The server speaks another orchestration protocol (plan D14).
    ProtocolDiffers {
        found: u32,
        needs: u32,
    },
    /// The caller's guard refused this environment; the code was not spent.
    Blocked(String),
    /// The exchange answered 401: the code expired or was already used.
    LinkExpiredOrUsed,
    /// The exchange failed some other way.
    ExchangeFailed,
    /// The sign-in lacks scopes Ticketry needs.
    MissingScopes(Vec<String>),
}

impl fmt::Display for ConnectRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAPairingLink => f.write_str("That is not a T3 Code pairing link."),
            Self::NoPort => f.write_str("This link has no port number."),
            Self::NotAnswering => f.write_str("T3 Code is not answering on this Mac."),
            Self::NotT3 | Self::ExchangeFailed => {
                f.write_str("The server at that link did not answer as T3 Code.")
            }
            Self::ProtocolDiffers { found, needs } => write!(
                f,
                "This T3 Code version cannot run Ticketry chats yet (protocol {found}, needs {needs})."
            ),
            Self::Blocked(reason) => f.write_str(reason),
            Self::LinkExpiredOrUsed => f.write_str("That link has expired or was already used."),
            Self::MissingScopes(missing) => {
                write!(
                    f,
                    "The link is missing permissions: {}.",
                    missing.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for ConnectRefusal {}

impl From<LinkRefusal> for ConnectRefusal {
    fn from(refusal: LinkRefusal) -> Self {
        match refusal {
            LinkRefusal::NotAPairingLink => Self::NotAPairingLink,
            LinkRefusal::NoPort => Self::NoPort,
        }
    }
}

/// A finished sign-in, ready to save.
#[derive(Debug)]
pub struct SignedIn {
    pub(crate) record: AttachedServerRecord,
}

impl SignedIn {
    /// What may be shown about the new connection.
    pub fn connection(&self) -> &AttachedConnection {
        &self.record.connection
    }

    /// Saves the sign-in (0600), replacing the earlier one in place.
    pub fn save(&self, data_dir: &std::path::Path) -> std::io::Result<()> {
        crate::attached_server_record::write_record(data_dir, &self.record)
    }
}

/// Connects with `link_text`. `guard` receives the server's environment id
/// and may refuse (plan D17); it runs before the code is sent.
pub async fn connect<G, F>(link_text: &str, guard: G) -> Result<SignedIn, ConnectRefusal>
where
    G: FnOnce(String) -> F,
    F: Future<Output = Result<(), String>>,
{
    let link = parse_pairing_link(link_text)?;
    let origin = link.local_origin();
    let descriptor = match read_descriptor(&origin).await {
        DescriptorRead::Answered(descriptor) => descriptor,
        DescriptorRead::NotT3 => return Err(ConnectRefusal::NotT3),
        DescriptorRead::NotAnswering => return Err(ConnectRefusal::NotAnswering),
    };
    if descriptor.orchestration_protocol_version != T3_PIN.protocol {
        return Err(ConnectRefusal::ProtocolDiffers {
            found: descriptor.orchestration_protocol_version,
            needs: T3_PIN.protocol,
        });
    }
    guard(descriptor.environment_id.clone())
        .await
        .map_err(ConnectRefusal::Blocked)?;
    match read_descriptor(&origin).await {
        DescriptorRead::Answered(current)
            if current.environment_id == descriptor.environment_id
                && current.orchestration_protocol_version == T3_PIN.protocol => {}
        DescriptorRead::NotAnswering => return Err(ConnectRefusal::NotAnswering),
        _ => return Err(ConnectRefusal::NotT3),
    }
    let exchanged = exchange_code(&origin, link.code_for_exchange())
        .await
        .map_err(|error| match error {
            AuthCallError::Unauthorized => ConnectRefusal::LinkExpiredOrUsed,
            AuthCallError::Transport => ConnectRefusal::NotAnswering,
            AuthCallError::Refused { .. } | AuthCallError::Unreadable => {
                ConnectRefusal::ExchangeFailed
            }
        })?;
    let missing: Vec<String> = REQUIRED_SCOPES
        .iter()
        .filter(|scope| !exchanged.scopes.iter().any(|held| held == *scope))
        .map(|scope| (*scope).to_owned())
        .collect();
    if !missing.is_empty() {
        return Err(ConnectRefusal::MissingScopes(missing));
    }
    let connected_at = Utc::now();
    let expires_at = i64::try_from(exchanged.expires_in_seconds)
        .ok()
        .and_then(chrono::Duration::try_seconds)
        .and_then(|lifetime| connected_at.checked_add_signed(lifetime))
        .unwrap_or(chrono::DateTime::<Utc>::MAX_UTC);
    Ok(SignedIn {
        record: AttachedServerRecord {
            connection: AttachedConnection {
                origin,
                environment_id: descriptor.environment_id,
                server_version: descriptor.server_version,
                protocol: descriptor.orchestration_protocol_version,
                scopes: exchanged.scopes,
                expires_at,
                connected_at,
            },
            bearer: exchanged.bearer,
        },
    })
}

#[cfg(test)]
#[path = "attached_sign_in_tests.rs"]
mod tests;

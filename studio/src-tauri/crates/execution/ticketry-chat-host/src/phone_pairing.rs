//! One phone pairing link: minted with the pinned CLI, shown only as a QR
//! image, and checked or withdrawn by its id.
//!
//! The link is `auth pairing create` with the two orchestration scopes, a
//! 5-minute lifetime and the label `ticketry-phone`. Its credential goes from
//! the CLI's output into a [`PairingToken`], into the pairing URL t3's own
//! `buildPairingUrl` would build (`<origin>/pair#token=<credential>`), and into
//! the QR image; the URL is dropped before returning. The QR image is the only
//! form of the credential that leaves this crate.

use std::fmt;

use serde::Deserialize;

use crate::auth_session::run_cli;
use crate::host_config::ChatHostConfig;
use crate::pairing::PairingToken;
use crate::phone_access::{PhoneAccessError, PHONE_LABEL};
use crate::phone_qr::qr_data_uri;

const PHONE_SCOPES: [&str; 2] = ["orchestration:read", "orchestration:operate"];
const PHONE_LINK_TTL: &str = "5m";

/// A minted phone link: its id, when it lapses, and its QR image.
pub struct PhonePairing {
    id: String,
    expires_at: String,
    qr_image: String,
}

impl PhonePairing {
    /// The link's id, used to check or withdraw it. Not a credential.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// When the link lapses, as the CLI printed it (ISO 8601).
    pub fn expires_at(&self) -> &str {
        &self.expires_at
    }

    /// The QR image, a `data:image/svg+xml` URI.
    pub fn qr_image(&self) -> &str {
        &self.qr_image
    }
}

impl fmt::Debug for PhonePairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairing")
            .field("id", &self.id)
            .field("expires_at", &self.expires_at)
            .field("qr_image", &format_args!("[redacted]"))
            .finish()
    }
}

/// The fields of `auth pairing create --json` this reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedLink {
    id: String,
    credential: String,
    #[serde(default)]
    expires_at: String,
}

/// The one field of each `auth pairing list --json` entry this reads.
#[derive(Deserialize)]
struct ListedLink {
    id: String,
}

/// `t3 auth pairing create --json --scope orchestration:read --scope
/// orchestration:operate --ttl 5m --label ticketry-phone`, rendered for
/// `origin`.
pub(crate) async fn mint_phone_pairing(
    config: &ChatHostConfig,
    origin: &str,
) -> Result<PhonePairing, PhoneAccessError> {
    let args = [
        "auth",
        "pairing",
        "create",
        "--json",
        "--scope",
        PHONE_SCOPES[0],
        "--scope",
        PHONE_SCOPES[1],
        "--ttl",
        PHONE_LINK_TTL,
        "--label",
        PHONE_LABEL,
    ];
    let mut stdout = run_cli(config, &args).await?;
    let parsed = serde_json::from_slice::<CreatedLink>(&stdout);
    stdout.fill(0);
    let CreatedLink {
        id,
        credential,
        expires_at,
    } = parsed.map_err(|_| PhoneAccessError::Unreadable)?;
    if credential.is_empty() || id.is_empty() {
        return Err(PhoneAccessError::Unreadable);
    }
    let token = PairingToken::from_credential(credential);
    let url = pairing_url(origin, &token);
    let qr_image = qr_data_uri(&url)?;
    drop(url);
    Ok(PhonePairing {
        id,
        expires_at,
        qr_image,
    })
}

/// `<origin>/pair#token=<credential>`, as t3's `buildPairingUrl` builds it.
fn pairing_url(origin: &str, token: &PairingToken) -> String {
    format!(
        "{}/pair#token={}",
        origin.trim_end_matches('/'),
        token.expose_for_url_fragment()
    )
}

/// Whether `auth pairing list --json` still lists `id`. The CLI lists only
/// links neither used nor expired nor withdrawn.
pub(crate) async fn pairing_still_open(
    config: &ChatHostConfig,
    id: &str,
) -> Result<bool, PhoneAccessError> {
    let stdout = run_cli(config, &["auth", "pairing", "list", "--json"]).await?;
    let links: Vec<ListedLink> =
        serde_json::from_slice(&stdout).map_err(|_| PhoneAccessError::Unreadable)?;
    Ok(links.iter().any(|link| link.id == id))
}

/// `t3 auth pairing revoke <id>`. The pinned CLI exits 0 for a link already
/// used, expired or unknown, so any success means the link no longer works.
pub(crate) async fn withdraw_phone_pairing(
    config: &ChatHostConfig,
    id: &str,
) -> Result<(), PhoneAccessError> {
    run_cli(config, &["auth", "pairing", "revoke", id]).await?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn pairing_url_for_test(origin: &str, credential: &str) -> String {
    pairing_url(
        origin,
        &PairingToken::from_credential(credential.to_owned()),
    )
}

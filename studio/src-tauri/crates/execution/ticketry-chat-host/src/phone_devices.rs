//! The phones paired through Ticketry, and revoking one.
//!
//! A session made from a pairing link takes the link's label, so the phones
//! Ticketry paired are exactly the sessions whose `client.label` is
//! `ticketry-phone`. Ticketry's own bearer sessions, the chat views', the
//! CLI's and unlabelled sessions are never listed or revoked here. The CLI
//! cannot see whether a phone is connected right now (that lives in the
//! server's memory), so only the persisted last connection is kept.
//!
//! The pinned CLI exits 0 when asked to revoke an unknown or already revoked
//! session, so the exit code cannot say which happened: revoke lists first and
//! runs no revoke for an id that is not a listed phone.

use serde::{Deserialize, Serialize};

use crate::auth_session::run_cli;
use crate::host_config::ChatHostConfig;
use crate::phone_access::{PhoneAccessError, PHONE_LABEL};

/// One phone paired through Ticketry. The session id is not a credential.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneDevice {
    pub session_id: String,
    pub device_type: Option<String>,
    pub os: Option<String>,
    pub browser: Option<String>,
    pub issued_at: Option<String>,
    pub last_connected_at: Option<String>,
    pub expires_at: Option<String>,
}

/// One entry of `auth session list --json`, read permissively.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedSession {
    session_id: String,
    #[serde(default)]
    client: ListedClient,
    #[serde(default)]
    issued_at: Option<String>,
    #[serde(default)]
    last_connected_at: Option<String>,
    #[serde(default)]
    expires_at: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedClient {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    device_type: Option<String>,
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    browser: Option<String>,
}

fn is_phone_session(session: &ListedSession) -> bool {
    session.client.label.as_deref() == Some(PHONE_LABEL)
}

/// The `ticketry-phone` sessions, newest first.
pub(crate) async fn list_phone_devices(
    config: &ChatHostConfig,
) -> Result<Vec<PhoneDevice>, PhoneAccessError> {
    let stdout = run_cli(config, &["auth", "session", "list", "--json"]).await?;
    let sessions: Vec<ListedSession> =
        serde_json::from_slice(&stdout).map_err(|_| PhoneAccessError::Unreadable)?;
    let mut devices: Vec<PhoneDevice> = sessions
        .into_iter()
        .filter(is_phone_session)
        .map(|session| PhoneDevice {
            session_id: session.session_id,
            device_type: session.client.device_type,
            os: session.client.os,
            browser: session.client.browser,
            issued_at: session.issued_at,
            last_connected_at: session.last_connected_at,
            expires_at: session.expires_at,
        })
        .collect();
    devices.sort_by(|a, b| b.issued_at.cmp(&a.issued_at));
    Ok(devices)
}

/// Revokes the phone `session_id`: `false` when it is not a listed phone (no
/// revoke runs), `true` once revoked. A revoke that fails or times out counts
/// as revoked when a fresh list no longer shows the phone.
pub(crate) async fn revoke_phone_device(
    config: &ChatHostConfig,
    session_id: &str,
) -> Result<bool, PhoneAccessError> {
    let listed = |devices: &[PhoneDevice]| devices.iter().any(|d| d.session_id == session_id);
    if !listed(&list_phone_devices(config).await?) {
        return Ok(false);
    }
    match run_cli(config, &["auth", "session", "revoke", session_id]).await {
        Ok(_) => Ok(true),
        Err(error) => match list_phone_devices(config).await {
            Ok(devices) if !listed(&devices) => Ok(true),
            _ => Err(error.into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_phone_fake::{session, PhoneFake};

    #[tokio::test]
    async fn phone_devices_lists_only_ticketry_phones_newest_first() {
        let fake = PhoneFake::new();
        fake.set_sessions(&json!([
            session("host", Some("ticketry-chat-host"), "2026-12-08T09:00:00Z"),
            session("cli", Some("t3 cli"), "2026-12-08T09:01:00Z"),
            session("view", Some("ticketry-chat"), "2026-12-08T09:02:00Z"),
            session("bare", None, "2026-12-08T09:03:00Z"),
            session("old-phone", Some("ticketry-phone"), "2026-12-07T09:00:00Z"),
            session("new-phone", Some("ticketry-phone"), "2026-12-08T09:04:00Z"),
        ]));
        let devices = list_phone_devices(&fake.config()).await.unwrap();
        let ids: Vec<&str> = devices.iter().map(|d| d.session_id.as_str()).collect();
        assert_eq!(ids, ["new-phone", "old-phone"]);
        assert_eq!(devices[0].os.as_deref(), Some("iOS"));
        assert_eq!(devices[0].browser, None);
        assert_eq!(devices[0].last_connected_at, None);
    }

    #[tokio::test]
    async fn phone_devices_reads_a_session_with_only_an_id() {
        let fake = PhoneFake::new();
        fake.set_sessions(&json!([
            {"sessionId": "x", "client": {"label": "ticketry-phone"}, "newField": 1}
        ]));
        let devices = list_phone_devices(&fake.config()).await.unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].issued_at, None);
    }

    #[tokio::test]
    async fn phone_devices_never_revokes_a_session_that_is_not_a_phone() {
        let fake = PhoneFake::new();
        fake.set_sessions(&json!([session(
            "host",
            Some("ticketry-chat-host"),
            "2026-12-08T09:00:00Z"
        )]));
        assert_eq!(revoke_phone_device(&fake.config(), "host").await, Ok(false));
        assert!(!fake
            .argv_log()
            .iter()
            .any(|line| line.starts_with("auth session revoke")));
    }

    #[tokio::test]
    async fn phone_devices_revokes_a_listed_phone_with_the_narrow_argv() {
        let fake = PhoneFake::new();
        let config = fake.config();
        fake.set_sessions(&json!([session(
            "phone",
            Some("ticketry-phone"),
            "2026-12-08T09:00:00Z"
        )]));
        assert_eq!(revoke_phone_device(&config, "phone").await, Ok(true));
        let home = config.t3_home();
        let expected = format!("auth session revoke phone --base-dir {}", home.display());
        assert!(fake.argv_log().contains(&expected), "{:?}", fake.argv_log());
    }

    #[tokio::test]
    async fn phone_devices_a_failed_revoke_counts_when_the_phone_is_gone() {
        let fake = PhoneFake::new();
        let phone = session("phone", Some("ticketry-phone"), "2026-12-08T09:00:00Z");
        fake.set_sessions(&json!([phone]));
        fake.set_sessions_after_revoke(&json!([]));
        fake.fail("session-revoke", 1, "");
        assert_eq!(revoke_phone_device(&fake.config(), "phone").await, Ok(true));

        let still = PhoneFake::new();
        still.set_sessions(&json!([phone]));
        still.fail("session-revoke", 1, "");
        assert_eq!(
            revoke_phone_device(&still.config(), "phone").await,
            Err(PhoneAccessError::Failed { status: Some(1) })
        );
    }
}

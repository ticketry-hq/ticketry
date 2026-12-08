//! Whether this T3 home is linked to T3 Connect, read only.
//!
//! `t3 connect status --json` answers beside the running sidecar. Ticketry
//! never logs in, links, unlinks, publishes or approves devices: the user does
//! that with the pinned CLI against the sidecar's home.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::auth_session::run_cli_within;
use crate::host_config::ChatHostConfig;
use crate::phone_access::PhoneAccessError;

/// This home's T3 Connect state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct T3ConnectStatus {
    pub authenticated: bool,
    pub linked: bool,
    pub revoked: bool,
    /// `None` when the CLI did not check reachability.
    pub reachable: Option<bool>,
}

#[derive(Deserialize)]
struct StatusOutput {
    #[serde(default)]
    authenticated: bool,
    #[serde(default)]
    linked: bool,
    #[serde(default)]
    revoked: bool,
    #[serde(default)]
    reachability: Option<Reachability>,
}

#[derive(Deserialize)]
struct Reachability {
    #[serde(default)]
    status: String,
}

/// A linked managed home checks relay reachability for up to 30 seconds
/// before it answers, so this one call gets longer than the CLI's usual 15.
pub(crate) const CONNECT_STATUS_TIMEOUT: Duration = Duration::from_secs(35);

/// `t3 connect status --json`, within `CONNECT_STATUS_TIMEOUT`.
pub(crate) async fn read_connect_status(
    config: &ChatHostConfig,
) -> Result<T3ConnectStatus, PhoneAccessError> {
    let stdout = run_cli_within(
        config,
        &["connect", "status", "--json"],
        CONNECT_STATUS_TIMEOUT,
    )
    .await?;
    parse_status(&stdout)
}

fn parse_status(stdout: &[u8]) -> Result<T3ConnectStatus, PhoneAccessError> {
    let output: StatusOutput =
        serde_json::from_slice(stdout).map_err(|_| PhoneAccessError::Unreadable)?;
    Ok(T3ConnectStatus {
        authenticated: output.authenticated,
        linked: output.linked,
        revoked: output.revoked,
        reachable: output
            .reachability
            .map(|reachability| reachability.status == "reachable"),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_phone_fake::PhoneFake;

    fn status(value: serde_json::Value) -> T3ConnectStatus {
        parse_status(value.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn t3_connect_status_reads_linked_not_linked_and_revoked() {
        let not_linked = status(json!({
            "desired": false, "authenticated": false, "linked": false, "revoked": false,
            "cloudUserId": null, "relayUrl": null, "publishAgentActivity": false,
            "relayClient": {}, "linkMode": null, "reachability": null,
        }));
        assert_eq!(
            not_linked,
            T3ConnectStatus {
                authenticated: false,
                linked: false,
                revoked: false,
                reachable: None
            }
        );
        let linked = status(json!({
            "desired": true, "authenticated": true, "linked": true, "revoked": false,
            "linkMode": "managed", "reachability": {"status": "reachable"},
        }));
        assert!(linked.linked && linked.authenticated && linked.reachable == Some(true));
        let revoked = status(json!({
            "authenticated": true, "linked": false, "revoked": true,
            "reachability": {"status": "unreachable"},
        }));
        assert!(revoked.revoked && !revoked.linked && revoked.reachable == Some(false));
    }

    #[tokio::test]
    async fn t3_connect_status_runs_the_read_only_command() {
        let fake = PhoneFake::new();
        fake.set_connect(&json!({"authenticated": true, "linked": true, "revoked": false}));
        let config = fake.config();
        let read = read_connect_status(&config).await.unwrap();
        assert!(read.linked);
        let expected = format!(
            "connect status --json --base-dir {}",
            config.t3_home().display()
        );
        assert_eq!(fake.argv_log(), [expected]);
    }

    /// The reachability check can outlast the CLI's usual 15 seconds; only
    /// this call gets the longer limit.
    #[tokio::test]
    async fn t3_connect_status_has_its_own_time_limit() {
        assert_eq!(CONNECT_STATUS_TIMEOUT, Duration::from_secs(35));
        let fake = PhoneFake::new();
        fake.set_connect(&json!({"authenticated": true, "linked": true, "revoked": false}));
        fake.delay("connect-status", 2);
        let config = fake.config();
        let args = ["connect", "status", "--json"];
        assert_eq!(
            run_cli_within(&config, &args, Duration::from_secs(1)).await,
            Err(crate::auth_session::AuthError::TimedOut)
        );
        assert!(read_connect_status(&config).await.unwrap().linked);
    }

    #[tokio::test]
    async fn t3_connect_status_a_failure_is_a_typed_error() {
        let fake = PhoneFake::new();
        fake.fail("connect-status", 1, "not json");
        assert_eq!(
            read_connect_status(&fake.config()).await,
            Err(PhoneAccessError::Failed { status: Some(1) })
        );
    }
}

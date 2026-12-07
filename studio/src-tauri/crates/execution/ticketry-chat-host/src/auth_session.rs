//! Bearer sessions issued through the pinned CLI.
//!
//! `t3 auth session issue --json` prints `{sessionId, token, expiresAt, …}`.
//! The output is read straight into [`IssuedSession`], whose token is a
//! redacting [`BearerToken`]; the raw output is never logged, written to disk
//! or sent to the frontend. The pinned CLI accepts `--ttl` and offers
//! `auth session revoke <id>`, so sessions are issued for 24 hours, replaced
//! before they lapse, and revoked when superseded or when Ticketry stops.

use std::fmt;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;

use crate::host_config::ChatHostConfig;
use crate::secret::BearerToken;
use crate::sidecar_process::t3_command;

const CLI_TIMEOUT: Duration = Duration::from_secs(15);
const SESSION_TTL: &str = "24h";
const SESSION_LABEL: &str = "ticketry-chat-host";

/// The scopes one session is issued with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Scopes(&'static [&'static str]);

impl Scopes {
    /// Reading threads and sending orchestration commands.
    pub(crate) const ORCHESTRATION: Self = Self(&["orchestration:read", "orchestration:operate"]);
    /// Writing server settings: held only for the start-up settings patch.
    pub(crate) const PROVIDERS_MANAGE: Self = Self(&["settings:write", "providers:manage"]);

    pub(crate) fn names(&self) -> &'static [&'static str] {
        self.0
    }
}

/// One issued session. Its `Debug` shows only the id.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssuedSession {
    pub(crate) session_id: String,
    pub(crate) token: BearerToken,
}

impl fmt::Debug for IssuedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedSession")
            .field("session_id", &self.session_id)
            .finish_non_exhaustive()
    }
}

/// Why no session was issued. Never carries the command's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AuthError {
    CouldNotStart,
    TimedOut,
    Failed { status: Option<i32> },
    Unreadable,
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CouldNotStart => f.write_str("the t3 auth command could not be started"),
            Self::TimedOut => f.write_str("the t3 auth command did not finish in 15 s"),
            Self::Failed { status: Some(code) } => {
                write!(f, "the t3 auth command exited with status {code}")
            }
            Self::Failed { status: None } => f.write_str("the t3 auth command was stopped"),
            Self::Unreadable => f.write_str("the t3 auth command printed no session"),
        }
    }
}

impl std::error::Error for AuthError {}

/// Runs one CLI call and returns its stdout. Stderr is discarded.
async fn run_cli(config: &ChatHostConfig, args: &[&str]) -> Result<Vec<u8>, AuthError> {
    let child = t3_command(config, args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| AuthError::CouldNotStart)?;
    let output = tokio::time::timeout(CLI_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| AuthError::TimedOut)?
        .map_err(|_| AuthError::CouldNotStart)?;
    if !output.status.success() {
        return Err(AuthError::Failed {
            status: output.status.code(),
        });
    }
    Ok(output.stdout)
}

/// `t3 auth session issue --json --ttl 24h --scope …`.
pub(crate) async fn issue_session(
    config: &ChatHostConfig,
    scopes: Scopes,
) -> Result<IssuedSession, AuthError> {
    let mut args = vec![
        "auth",
        "session",
        "issue",
        "--json",
        "--ttl",
        SESSION_TTL,
        "--label",
        SESSION_LABEL,
    ];
    for scope in scopes.names() {
        args.extend(["--scope", scope]);
    }
    let mut stdout = run_cli(config, &args).await?;
    let parsed = serde_json::from_slice::<IssuedSession>(&stdout);
    stdout.fill(0);
    let session = parsed.map_err(|_| AuthError::Unreadable)?;
    if session.token.is_empty() || session.session_id.is_empty() {
        return Err(AuthError::Unreadable);
    }
    Ok(session)
}

/// `t3 auth session revoke <id>`. Best effort: a failure leaves the session to
/// lapse at its TTL.
pub(crate) async fn revoke_session(config: &ChatHostConfig, session_id: &str) {
    if let Err(error) = run_cli(config, &["auth", "session", "revoke", session_id]).await {
        eprintln!("[chat-host] could not revoke a superseded session: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeT3;

    #[tokio::test]
    async fn the_token_is_parsed_and_redacted() {
        let fake = FakeT3::new();
        let session = issue_session(&fake.config(1), Scopes::ORCHESTRATION)
            .await
            .unwrap();
        assert!(session.token.expose_for_header().starts_with("tok-"));
        let debug = format!("{session:?} {:?}", session.token);
        assert!(!debug.contains("tok-"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        let args = fake.read("auth.args");
        assert!(
            args.contains("--ttl 24h")
                && args.contains("--scope orchestration:read --scope orchestration:operate"),
            "{args}"
        );
    }

    #[tokio::test]
    async fn a_failing_cli_is_a_typed_error_without_output() {
        let fake = FakeT3::new();
        fake.set("issue-exit", "3");
        let error = issue_session(&fake.config(1), Scopes::ORCHESTRATION)
            .await
            .unwrap_err();
        assert_eq!(error, AuthError::Failed { status: Some(3) });
        assert!(!error.to_string().contains("leaked-output"));
    }

    #[tokio::test]
    async fn a_second_issue_returns_a_new_session() {
        let fake = FakeT3::new();
        let config = fake.config(1);
        let first = issue_session(&config, Scopes::ORCHESTRATION).await.unwrap();
        let second = issue_session(&config, Scopes::ORCHESTRATION).await.unwrap();
        assert_ne!(first.session_id, second.session_id);
        assert_ne!(
            first.token.expose_for_header(),
            second.token.expose_for_header()
        );
        revoke_session(&config, &first.session_id).await;
        assert!(fake
            .invocations()
            .iter()
            .any(|line| line.starts_with(&format!("auth session revoke {}", first.session_id))));
    }
}

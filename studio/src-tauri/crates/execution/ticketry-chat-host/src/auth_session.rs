//! Bearer sessions issued through the pinned CLI.
//!
//! `t3 auth session issue --json` prints `{sessionId, token, expiresAt, …}`.
//! The output is read straight into [`IssuedSession`], whose token is a
//! redacting [`BearerToken`]; the raw output is never logged, written to disk
//! or sent to the frontend. The pinned CLI accepts `--ttl` and offers
//! `auth session revoke <id>`. The orchestration session is issued for 24
//! hours and replaced before it lapses; the settings session for 10 minutes.
//!
//! Every session is issued through a [`SessionLedger`], which outlives any
//! one bring-up. A session leaves the ledger only once its revoke has run, so
//! one issued inside a bring-up that was cancelled, or held by a sidecar that
//! died, is still revoked by [`SessionLedger::revoke_all`], and a revoke cut
//! short at quit is still counted. A revoke that fails or is cut short leaves
//! the session to lapse at its TTL.

use std::fmt;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

use crate::host_config::ChatHostConfig;
use crate::secret::BearerToken;
use crate::sidecar_process::t3_command;

const CLI_TIMEOUT: Duration = Duration::from_secs(15);
const SESSION_LABEL: &str = "ticketry-chat-host";

/// The scopes one session is issued with, and how long it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Scopes {
    names: &'static [&'static str],
    ttl: &'static str,
}

impl Scopes {
    /// Reading threads and sending orchestration commands.
    pub(crate) const ORCHESTRATION: Self = Self {
        names: &["orchestration:read", "orchestration:operate"],
        ttl: "24h",
    };
    /// Writing server settings: held only for the start-up settings patch.
    pub(crate) const PROVIDERS_MANAGE: Self = Self {
        names: &["settings:write", "providers:manage"],
        ttl: "10m",
    };

    /// Registering, removing and reconciling run servers (D-3): the settings
    /// scopes, plus the read `server.getSettings` needs.
    pub(crate) const RUN_SERVERS: Self = Self {
        names: &["orchestration:read", "settings:write", "providers:manage"],
        ttl: "10m",
    };

    pub(crate) fn names(&self) -> &'static [&'static str] {
        self.names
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

/// Runs one CLI call within 15 seconds and returns its stdout. Stderr is
/// discarded. Used by the bearer sessions here and by every phone pairing and
/// device call.
pub(crate) async fn run_cli(config: &ChatHostConfig, args: &[&str]) -> Result<Vec<u8>, AuthError> {
    run_cli_within(config, args, CLI_TIMEOUT).await
}

/// `run_cli` with its own time limit, for the one call that needs longer.
pub(crate) async fn run_cli_within(
    config: &ChatHostConfig,
    args: &[&str],
    timeout: Duration,
) -> Result<Vec<u8>, AuthError> {
    let child = t3_command(config, args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| AuthError::CouldNotStart)?;
    let output = tokio::time::timeout(timeout, child.wait_with_output())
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

/// `t3 auth session issue --json --ttl <ttl> --scope …`.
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
        scopes.ttl,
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
        eprintln!("[chat-host] could not revoke session {session_id}: {error}");
    }
}

/// The ids of every session issued and not yet revoked. Clones share it.
#[derive(Clone, Debug, Default)]
pub(crate) struct SessionLedger(Arc<Mutex<Vec<String>>>);

impl SessionLedger {
    /// Issues a session and records its id before returning it, with no await
    /// in between, so a cancelled caller cannot lose track of it.
    pub(crate) async fn issue(
        &self,
        config: &ChatHostConfig,
        scopes: Scopes,
    ) -> Result<IssuedSession, AuthError> {
        let session = issue_session(config, scopes).await?;
        self.0.lock().unwrap().push(session.session_id.clone());
        Ok(session)
    }

    /// Revokes one session, then forgets it.
    pub(crate) async fn revoke(&self, config: &ChatHostConfig, session_id: &str) {
        revoke_session(config, session_id).await;
        self.0.lock().unwrap().retain(|id| id != session_id);
    }

    /// Revokes every session still recorded, all at once, each within the
    /// CLI timeout.
    pub(crate) async fn revoke_all(&self, config: &ChatHostConfig) {
        let ids = self.outstanding();
        futures_util::future::join_all(ids.iter().map(|id| self.revoke(config, id))).await;
    }

    /// The ids not yet revoked.
    pub(crate) fn outstanding(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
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
            args.contains("--ttl 24h --label ticketry-chat-host")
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

    #[tokio::test]
    async fn the_settings_session_lives_ten_minutes() {
        let fake = FakeT3::new();
        issue_session(&fake.config(1), Scopes::PROVIDERS_MANAGE)
            .await
            .unwrap();
        let args = fake.read("auth.args");
        assert!(
            args.contains("--ttl 10m")
                && args.contains("--scope settings:write --scope providers:manage"),
            "{args}"
        );
    }

    #[tokio::test]
    async fn the_run_server_session_reads_and_writes_settings_for_ten_minutes() {
        let fake = FakeT3::new();
        issue_session(&fake.config(1), Scopes::RUN_SERVERS)
            .await
            .unwrap();
        let args = fake.read("auth.args");
        assert!(
            args.contains("--ttl 10m")
                && args.contains(
                    "--scope orchestration:read --scope settings:write --scope providers:manage"
                ),
            "{args}"
        );
    }

    #[tokio::test]
    async fn the_ledger_revokes_what_it_issued_and_forgets_what_was_revoked() {
        let fake = FakeT3::new();
        let config = fake.config(1);
        let ledger = SessionLedger::default();
        let first = ledger.issue(&config, Scopes::ORCHESTRATION).await.unwrap();
        let second = ledger
            .issue(&config, Scopes::PROVIDERS_MANAGE)
            .await
            .unwrap();
        assert_eq!(
            ledger.outstanding(),
            [first.session_id.clone(), second.session_id.clone()]
        );
        ledger.revoke(&config, &first.session_id).await;
        assert_eq!(ledger.outstanding(), [second.session_id.clone()]);
        ledger.revoke_all(&config).await;
        assert!(ledger.outstanding().is_empty());
        let revoked: Vec<String> = fake
            .invocations()
            .into_iter()
            .filter_map(|line| {
                let id = line.strip_prefix("auth session revoke ")?;
                id.split_whitespace().next().map(str::to_owned)
            })
            .collect();
        assert_eq!(revoked, [first.session_id, second.session_id]);
    }
}

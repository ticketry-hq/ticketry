//! One-time sign-in tokens for a chat web view.
//!
//! Both endpoints run a command that prints T3's `auth pairing create --json`
//! output: the supervised host runs the pinned CLI against its own T3 home, and
//! the development file names its own command. The credential is single-use and
//! short lived; it goes straight into `/<env>/<thread>#token=…`, where T3
//! exchanges it for a session cookie and removes the fragment.

use std::fmt;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use crate::chat_endpoint::ChatEndpoint;

const PAIRING_TIMEOUT: Duration = Duration::from_secs(10);

/// A one-time pairing credential. Its `Debug` never shows the value.
pub struct PairingToken(String);

impl PairingToken {
    /// Wraps a credential already parsed from the CLI's output.
    pub(crate) fn from_credential(credential: String) -> Self {
        Self(credential)
    }

    /// The credential, percent-encoded for a URL fragment. The only way out.
    pub fn expose_for_url_fragment(&self) -> String {
        let mut encoded = String::with_capacity(self.0.len());
        for byte in self.0.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                encoded.push(byte as char);
            } else {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
        encoded
    }
}

impl fmt::Debug for PairingToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingToken([redacted])")
    }
}

/// Why no token was minted. Never carries the command's output.
#[derive(Debug, PartialEq, Eq)]
pub enum PairingError {
    CouldNotStart,
    TimedOut,
    Failed { status: Option<i32> },
    Unreadable,
}

impl fmt::Display for PairingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CouldNotStart => f.write_str("the pairing command could not be started"),
            Self::TimedOut => f.write_str("the pairing command did not finish in 10 s"),
            Self::Failed { status } => match status {
                Some(code) => write!(f, "the pairing command exited with status {code}"),
                None => f.write_str("the pairing command was stopped by a signal"),
            },
            Self::Unreadable => f.write_str("the pairing command printed no credential"),
        }
    }
}

impl std::error::Error for PairingError {}

#[derive(Deserialize)]
struct PairingOutput {
    credential: String,
}

/// Mints a one-time sign-in token from `endpoint`.
pub async fn mint_pairing_token<E: ChatEndpoint + ?Sized>(
    endpoint: &E,
) -> Result<PairingToken, PairingError> {
    endpoint.mint_pairing_token().await
}

/// Runs a pairing command and reads its credential. Stderr is discarded and
/// stdout is never formatted.
pub(crate) async fn run_pairing_command(
    mut command: Command,
) -> Result<PairingToken, PairingError> {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| PairingError::CouldNotStart)?;
    let output = tokio::time::timeout(PAIRING_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| PairingError::TimedOut)?
        .map_err(|_| PairingError::CouldNotStart)?;
    if !output.status.success() {
        return Err(PairingError::Failed {
            status: output.status.code(),
        });
    }
    let parsed: PairingOutput =
        serde_json::from_slice(&output.stdout).map_err(|_| PairingError::Unreadable)?;
    if parsed.credential.is_empty() {
        return Err(PairingError::Unreadable);
    }
    Ok(PairingToken(parsed.credential))
}

/// The development file's argv command, run without a shell.
pub(crate) fn argv_command(argv: &[String]) -> Result<Command, PairingError> {
    let (program, arguments) = argv.split_first().ok_or(PairingError::CouldNotStart)?;
    let mut command = Command::new(program);
    command.args(arguments);
    Ok(command)
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;

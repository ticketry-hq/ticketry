//! The chat host's own health. It is published on its own event and never
//! becomes Studio's service health: a failed sidecar leaves Studio usable.

use serde::ser::{Serialize, SerializeStruct, Serializer};

/// Why the host is not running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatHostStatusReason {
    /// Another server holds this profile's T3 home and could not be adopted.
    HomeInUse,
    /// A macOS managed-preferences profile stopped T3 from starting.
    ManagedPolicy,
    /// The pinned CLI would not issue a session, or the server refused it.
    SignInRefused,
    /// The executable could not be started.
    SpawnFailed,
    /// Restarts failed five times in a row; Retry or the slow probe resumes.
    GaveUp,
    /// The host settings patch (no thread continuation after a T3 update)
    /// failed on every attempt; Retry or the slow probe resumes.
    SettingsRefused,
    /// The installed `t3` no longer hashes to the pinned value, so it was not
    /// run; the install is damaged and Reinstall is a person's click.
    ExecutableChanged,
    /// The user's own server: another T3 server answers on the saved
    /// address, so nothing signed in is sent there (plan D20).
    ServerChanged,
    /// The user's own server refused the saved sign-in; a new pairing link
    /// restores it.
    SignInExpired,
}

impl ChatHostStatusReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HomeInUse => "homeInUse",
            Self::ManagedPolicy => "managedPolicy",
            Self::SignInRefused => "signInRefused",
            Self::SpawnFailed => "spawnFailed",
            Self::GaveUp => "gaveUp",
            Self::SettingsRefused => "settingsRefused",
            Self::ExecutableChanged => "executableChanged",
            Self::ServerChanged => "serverChanged",
            Self::SignInExpired => "signInExpired",
        }
    }
}

/// The per-host status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatHostStatus {
    /// No executable is configured.
    Off,
    Starting,
    Ready,
    /// Running, but the last health poll had no answer.
    Unreachable,
    Failed(ChatHostStatusReason),
    /// A live server in this profile's home is not the pinned release.
    VersionMismatch {
        found: String,
        expected: String,
    },
}

impl ChatHostStatus {
    pub fn state(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Unreachable => "unreachable",
            Self::Failed(_) => "failed",
            Self::VersionMismatch { .. } => "versionMismatch",
        }
    }
}

/// `{state, reason, found, expected}`, with `null` for what does not apply.
impl Serialize for ChatHostStatus {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (reason, found, expected) = match self {
            Self::Failed(reason) => (Some(reason.as_str()), None, None),
            Self::VersionMismatch { found, expected } => {
                (None, Some(found.as_str()), Some(expected.as_str()))
            }
            _ => (None, None, None),
        };
        let mut payload = serializer.serialize_struct("ChatHostStatus", 4)?;
        payload.serialize_field("state", self.state())?;
        payload.serialize_field("reason", &reason)?;
        payload.serialize_field("found", &found)?;
        payload.serialize_field("expected", &expected)?;
        payload.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_serializes_to_the_event_payload() {
        let cases = [
            (
                ChatHostStatus::Off,
                r#"{"state":"off","reason":null,"found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Starting,
                r#"{"state":"starting","reason":null,"found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Ready,
                r#"{"state":"ready","reason":null,"found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Unreachable,
                r#"{"state":"unreachable","reason":null,"found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::HomeInUse),
                r#"{"state":"failed","reason":"homeInUse","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::ManagedPolicy),
                r#"{"state":"failed","reason":"managedPolicy","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::SignInRefused),
                r#"{"state":"failed","reason":"signInRefused","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::SpawnFailed),
                r#"{"state":"failed","reason":"spawnFailed","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::GaveUp),
                r#"{"state":"failed","reason":"gaveUp","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::SettingsRefused),
                r#"{"state":"failed","reason":"settingsRefused","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::ExecutableChanged),
                r#"{"state":"failed","reason":"executableChanged","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::ServerChanged),
                r#"{"state":"failed","reason":"serverChanged","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired),
                r#"{"state":"failed","reason":"signInExpired","found":null,"expected":null}"#,
            ),
            (
                ChatHostStatus::VersionMismatch {
                    found: "0.1.15".into(),
                    expected: "0.1.14".into(),
                },
                r#"{"state":"versionMismatch","reason":null,"found":"0.1.15","expected":"0.1.14"}"#,
            ),
        ];
        for (status, expected) in cases {
            assert_eq!(serde_json::to_string(&status).unwrap(), expected);
        }
    }
}

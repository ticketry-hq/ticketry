//! The one T3 release this build supervises, and the check that refuses any
//! other server before a command is sent.
//!
//! Phase 0 pinned `t3@0.1.14` (archive sha256 below, orchestration protocol 2,
//! database migration 130). The archive checksum is recorded for packaging in
//! Phase 5; Phase 2 runs a development executable and compares the running
//! server's environment descriptor instead. No commit hash is pinned: Phase 0
//! did not record one, so the archive checksum stands in for it.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;

/// HTTP header naming the orchestration protocol on every request.
pub(crate) const PROTOCOL_HEADER: &str = "x-t3-orchestration-protocol";
const DESCRIPTOR_PATH: &str = "/.well-known/t3/environment";

/// A pinned T3 release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct T3Pin {
    pub version: &'static str,
    pub archive_sha256: &'static str,
    pub protocol: u32,
    pub migration: u32,
}

/// The release this build of Ticketry speaks to.
pub const T3_PIN: T3Pin = T3Pin {
    version: "0.1.14",
    archive_sha256: "3c81a83ff430ab595097d573b78adeb4b2106b981bba0ea1f8d138af7c7260ab",
    protocol: 2,
    migration: 130,
};

/// `GET /.well-known/t3/environment`, read permissively.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnvironmentDescriptor {
    pub(crate) environment_id: String,
    #[serde(default)]
    pub(crate) server_version: String,
    #[serde(default)]
    pub(crate) orchestration_protocol_version: u32,
    #[serde(default)]
    pub(crate) database_migration: u32,
}

/// One field of the descriptor that differs from the pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PinMismatch {
    pub(crate) field: &'static str,
    pub(crate) found: String,
    pub(crate) expected: String,
}

impl fmt::Display for PinMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "T3 {} is {}, this build expects {}",
            self.field, self.found, self.expected
        )
    }
}

impl T3Pin {
    /// The protocol version as the header and query parameter carry it.
    pub(crate) fn protocol_text(&self) -> String {
        self.protocol.to_string()
    }

    /// Passes only a server of the pinned version, protocol and migration.
    pub(crate) fn check(&self, descriptor: &EnvironmentDescriptor) -> Result<(), PinMismatch> {
        let mismatch = |field, found: String, expected: String| PinMismatch {
            field,
            found,
            expected,
        };
        if descriptor.server_version != self.version {
            return Err(mismatch(
                "version",
                descriptor.server_version.clone(),
                self.version.to_owned(),
            ));
        }
        if descriptor.orchestration_protocol_version != self.protocol {
            return Err(mismatch(
                "protocol",
                descriptor.orchestration_protocol_version.to_string(),
                self.protocol.to_string(),
            ));
        }
        if descriptor.database_migration != self.migration {
            return Err(mismatch(
                "migration",
                descriptor.database_migration.to_string(),
                self.migration.to_string(),
            ));
        }
        Ok(())
    }
}

/// Reads the environment descriptor; `None` when nothing readable answers.
pub(crate) async fn fetch_environment(
    origin: &str,
    timeout: Duration,
) -> Option<EnvironmentDescriptor> {
    let client = reqwest::Client::builder().timeout(timeout).build().ok()?;
    let response = client
        .get(format!("{origin}{DESCRIPTOR_PATH}"))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.bytes().await.ok()?;
    serde_json::from_slice(&body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned() -> EnvironmentDescriptor {
        EnvironmentDescriptor {
            environment_id: "env".to_owned(),
            server_version: "0.1.14".to_owned(),
            orchestration_protocol_version: 2,
            database_migration: 130,
        }
    }

    #[test]
    fn the_pinned_descriptor_passes() {
        assert_eq!(T3_PIN.check(&pinned()), Ok(()));
    }

    #[test]
    fn each_mismatching_field_is_named_with_found_and_expected() {
        let mut version = pinned();
        version.server_version = "0.1.15".to_owned();
        let mut protocol = pinned();
        protocol.orchestration_protocol_version = 3;
        let mut migration = pinned();
        migration.database_migration = 131;
        for (descriptor, field, found, expected) in [
            (version, "version", "0.1.15", "0.1.14"),
            (protocol, "protocol", "3", "2"),
            (migration, "migration", "131", "130"),
        ] {
            let mismatch = T3_PIN.check(&descriptor).unwrap_err();
            assert_eq!(mismatch.field, field);
            assert_eq!(mismatch.found, found);
            assert_eq!(mismatch.expected, expected);
        }
    }

    #[test]
    fn the_recorded_descriptor_reads_with_unknown_fields() {
        let text = r#"{"environmentId":"bd74","label":"x","serverVersion":"0.1.14",
            "orchestrationProtocolVersion":2,"databaseMigration":130,"capabilities":{}}"#;
        let descriptor: EnvironmentDescriptor = serde_json::from_str(text).unwrap();
        assert_eq!(descriptor.environment_id, "bd74");
        assert_eq!(T3_PIN.check(&descriptor), Ok(()));
    }
}

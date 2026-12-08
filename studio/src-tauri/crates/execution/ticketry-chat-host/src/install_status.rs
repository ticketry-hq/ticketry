//! The install status the desktop relays on `chat-host-install` (D-43).
//!
//! It is the installed runtime's own state, beside the host status. On the
//! wire it is camelCase with a `state` tag, and every value also carries the
//! pin's `version` and `archiveBytes`, so the page needs no copy of the pin.
//! No value carries a path or a URL.

use serde::{Serialize, Serializer};

use crate::release_pin::t3_release_pin;

/// Where the pinned runtime stands for this data directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(remote = "Self", tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ChatHostInstallStatus {
    /// This Mac cannot run the chat host (macOS before 14, D-46).
    Unsupported,
    /// `TICKETRY_T3_EXECUTABLE` or the development file supplies the host.
    External,
    /// Another Ticketry owns this data directory.
    NotOwned,
    /// This launch uses the user's own T3 Code server: nothing is installed
    /// (plan S5, D-92).
    Attached,
    /// A record exists; the launch-time tree check has not answered yet.
    Checking,
    /// Nothing installed. `complete` when the partial holds every byte.
    NotInstalled { partial_bytes: u64, complete: bool },
    /// Another version is installed; this pin's must be downloaded.
    UpdateNeeded { installed_version: String, partial_bytes: u64 },
    Downloading { received: u64, total: u64, attempt: u32 },
    Retrying { in_seconds: u64, attempt: u32, reason: RetryReason },
    Verifying,
    Unpacking { files: u64, total_files: u64 },
    Installed { version: String },
    /// The installed tree no longer matches the pin; only Reinstall helps.
    Damaged,
    Failed {
        reason: InstallFailureReason,
        partial_bytes: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        needed: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        available: Option<u64>,
    },
}

/// Why a retry is waiting: no connection was made, or one was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RetryReason {
    Connect,
    Lost,
}

/// Why an install failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallFailureReason {
    Offline,
    Network,
    ReleaseMissing,
    InsecureRedirect,
    SizeMismatch,
    ChecksumMismatch,
    ExtractRefused,
    TreeMismatch,
    DiskFull,
    WriteFailed,
    WrongFile,
}

/// Why an install command did not act; the panel shows it inline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallRefusal {
    Unsupported,
    External,
    NotOwned,
    Busy,
    /// An attached launch: the user's own server needs no install.
    AttachedServer,
}

/// The derived, tagged form of a status: `ChatHostInstallStatus::serialize`
/// is the inherent function `serde(remote = "Self")` generates.
struct Tagged<'a>(&'a ChatHostInstallStatus);

impl Serialize for Tagged<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ChatHostInstallStatus::serialize(self.0, serializer)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<'a> {
    #[serde(flatten)]
    status: Tagged<'a>,
    /// Left out for `installed`, whose own `version` is the pin's.
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<&'a str>,
    archive_bytes: u64,
}

impl Serialize for ChatHostInstallStatus {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let pin = t3_release_pin();
        let version = (!matches!(self, Self::Installed { .. })).then_some(pin.version.as_str());
        Envelope { status: Tagged(self), version, archive_bytes: pin.asset.bytes }
            .serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn wire(status: &ChatHostInstallStatus) -> Value {
        serde_json::to_value(status).unwrap()
    }

    #[test]
    fn every_status_serialises_with_its_tag_and_the_pin() {
        use ChatHostInstallStatus as S;
        let failed = S::Failed {
            reason: InstallFailureReason::DiskFull,
            partial_bytes: 5,
            needed: Some(10),
            available: Some(3),
        };
        let cases = [
            (S::Unsupported, json!({"state": "unsupported"})),
            (S::External, json!({"state": "external"})),
            (S::NotOwned, json!({"state": "notOwned"})),
            (S::Attached, json!({"state": "attached"})),
            (S::Checking, json!({"state": "checking"})),
            (S::NotInstalled { partial_bytes: 7, complete: false }, json!({"state": "notInstalled", "partialBytes": 7, "complete": false})),
            (S::UpdateNeeded { installed_version: "0.1.13".into(), partial_bytes: 0 }, json!({"state": "updateNeeded", "installedVersion": "0.1.13", "partialBytes": 0})),
            (S::Downloading { received: 1, total: 2, attempt: 1 }, json!({"state": "downloading", "received": 1, "total": 2, "attempt": 1})),
            (S::Retrying { in_seconds: 4, attempt: 2, reason: RetryReason::Connect }, json!({"state": "retrying", "inSeconds": 4, "attempt": 2, "reason": "connect"})),
            (S::Verifying, json!({"state": "verifying"})),
            (S::Unpacking { files: 3, total_files: 9 }, json!({"state": "unpacking", "files": 3, "totalFiles": 9})),
            (S::Installed { version: "0.1.14".into() }, json!({"state": "installed", "version": "0.1.14"})),
            (S::Damaged, json!({"state": "damaged"})),
            (failed, json!({"state": "failed", "reason": "diskFull", "partialBytes": 5, "needed": 10, "available": 3})),
            (
                S::Failed { reason: InstallFailureReason::ChecksumMismatch, partial_bytes: 0, needed: None, available: None },
                json!({"state": "failed", "reason": "checksumMismatch", "partialBytes": 0}),
            ),
        ];
        let pin = t3_release_pin();
        for (status, mut expected) in cases {
            let object = expected.as_object_mut().unwrap();
            object.entry("version").or_insert(json!(pin.version));
            object.insert("archiveBytes".into(), json!(pin.asset.bytes));
            assert_eq!(wire(&status), expected, "{status:?}");
            let text = serde_json::to_string(&status).unwrap();
            assert_eq!(text.matches("\"version\"").count(), 1, "{text}");
        }
    }

    #[test]
    fn reasons_and_refusals_are_camel_case() {
        let reasons = [
            (InstallFailureReason::Offline, "offline"),
            (InstallFailureReason::Network, "network"),
            (InstallFailureReason::ReleaseMissing, "releaseMissing"),
            (InstallFailureReason::InsecureRedirect, "insecureRedirect"),
            (InstallFailureReason::SizeMismatch, "sizeMismatch"),
            (InstallFailureReason::ChecksumMismatch, "checksumMismatch"),
            (InstallFailureReason::ExtractRefused, "extractRefused"),
            (InstallFailureReason::TreeMismatch, "treeMismatch"),
            (InstallFailureReason::DiskFull, "diskFull"),
            (InstallFailureReason::WriteFailed, "writeFailed"),
            (InstallFailureReason::WrongFile, "wrongFile"),
        ];
        for (reason, text) in reasons {
            assert_eq!(serde_json::to_value(reason).unwrap(), json!(text));
        }
        let refusals = [
            (InstallRefusal::Unsupported, "unsupported"),
            (InstallRefusal::External, "external"),
            (InstallRefusal::NotOwned, "notOwned"),
            (InstallRefusal::Busy, "busy"),
            (InstallRefusal::AttachedServer, "attachedServer"),
        ];
        for (refusal, text) in refusals {
            assert_eq!(serde_json::to_value(refusal).unwrap(), json!(text));
        }
    }
}

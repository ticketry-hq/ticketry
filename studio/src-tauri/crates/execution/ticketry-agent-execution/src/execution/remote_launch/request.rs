use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ticketry_runs::{BoardLaunchReceipt, RunHostKind};
use ticketry_settings::LaunchChoice;
use uuid::Uuid;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardLaunchRequest {
    pub request_id: String,
    pub work_item_id: String,
    pub person_id: String,
    pub host: Option<RunHostKind>,
    /// The model the person picked; none takes what this Mac resolves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<LaunchChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub just_chat: bool,
    /// The state an automatic start is for. The destination waits until its
    /// own copy of the ticket has reached it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_id: Option<String>,
}

impl BoardLaunchRequest {
    pub(super) fn validated(mut self) -> Option<Self> {
        self.request_id = Uuid::parse_str(&self.request_id).ok()?.simple().to_string();
        self.work_item_id = Uuid::parse_str(&self.work_item_id)
            .ok()?
            .simple()
            .to_string();
        self.person_id = Uuid::parse_str(&self.person_id).ok()?.simple().to_string();
        Some(self)
    }

    pub(super) fn key(&self, source_mac_id: &str) -> String {
        let mut hash = Sha256::new();
        hash.update(b"board-remote-launch\0");
        hash.update(source_mac_id.as_bytes());
        hash.update([0]);
        hash.update(self.request_id.as_bytes());
        format!("{:x}", hash.finalize())
    }

    pub(super) fn matches(&self, receipt: &BoardLaunchReceipt, source_mac_id: &str) -> bool {
        receipt.source_mac_id == source_mac_id
            && receipt.issue_id == self.work_item_id
            && receipt.person_id == self.person_id
            && receipt.requested_host.as_deref() == self.host.map(RunHostKind::as_str)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardLaunchAccepted {
    pub mac_name: String,
    pub run_id: String,
    pub host: RunHostKind,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardLaunchRefusal {
    pub mac_name: String,
    pub code: String,
}

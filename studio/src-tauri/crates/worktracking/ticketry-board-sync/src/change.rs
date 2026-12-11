use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

// Journal metadata, never a writable row field or a snapshot column.
pub(crate) const DESTINATION_STATE_GROUP: &str = "_destination_state_group";
pub(crate) const STATE_GROUPS: [&str; 5] =
    ["backlog", "unstarted", "started", "completed", "cancelled"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Author {
    pub person_id: String,
    pub person_name: String,
    pub mac_name: String,
}

impl Author {
    pub(crate) fn valid(&self) -> bool {
        uuid::Uuid::parse_str(&self.person_id).is_ok()
            && [&self.person_name, &self.mac_name].iter().all(|name| {
                !name.trim().is_empty()
                    && name.chars().count() <= 120
                    && !name.chars().any(char::is_control)
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Change {
    pub sequence: i64,
    pub change_id: String,
    pub mac_id: String,
    pub author: Option<Author>,
    pub physical_ms: i64,
    pub logical: i64,
    pub table_name: String,
    pub row_id: String,
    pub present: bool,
    pub seen: BTreeMap<String, [i64; 2]>,
    pub fields: Vec<String>,
    pub row: Value,
}

impl Change {
    pub(crate) fn destination_state_id(&self) -> Option<&str> {
        if self.table_name != "worktracker_issue"
            || !self.present
            || !self.fields.iter().any(|field| field == "state_id")
        {
            return None;
        }
        self.row["state_id"].as_str()
    }

    pub(crate) fn observes(&self, other: &Self) -> bool {
        self.seen
            .get(&other.mac_id)
            .is_some_and(|stamp| stamp >= &[other.physical_ms, other.logical])
    }

    pub fn stamp(&self) -> (i64, i64, &str) {
        (self.physical_ms, self.logical, &self.mac_id)
    }
}

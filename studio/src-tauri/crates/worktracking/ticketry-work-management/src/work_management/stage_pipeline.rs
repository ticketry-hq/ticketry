//! Versioned launch-binding pipeline contract. Merge is reserved for Ticketry.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StagePipelineStepKind {
    Agent,
    Shell,
    Merge,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StagePipelineStep {
    #[serde(default)]
    pub id: String,
    pub kind: StagePipelineStepKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StagePipelineDefinition {
    pub version: u32,
    pub success_state_id: String,
    pub steps: Vec<StagePipelineStep>,
}

impl StagePipelineStep {
    pub(crate) fn merge() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            kind: StagePipelineStepKind::Merge,
            name: "Merge".to_owned(),
            prompt: None,
            skills: Vec::new(),
            command: None,
            timeout_seconds: None,
        }
    }
}

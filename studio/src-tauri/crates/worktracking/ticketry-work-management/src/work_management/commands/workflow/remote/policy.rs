//! Portable observation of the workflow edge and destination policy used by a Board request.

use serde_json::json;
use sha2::{Digest, Sha256};
use ticketry_entities::{issue_type, issue_type_transition, launch_binding, state};

use super::BoardWorkflowRequest;

impl BoardWorkflowRequest {
    /// Observe the shared policy that authorizes this action. The local revision,
    /// numeric row IDs, timestamps, and provider profile are installation facts.
    pub fn observe_policy(
        kind: &issue_type::Model,
        edge: &issue_type_transition::Model,
        destination: &state::Model,
        binding: &launch_binding::Model,
    ) -> String {
        let mut observed = json!({
            "issueType": [kind.id, kind.start_state_id, kind.is_pathfind],
            "edge": [edge.from_state_id, edge.to_state_id, edge.agent_allowed, edge.handoff],
            "destination": [destination.id, destination.group, destination.name],
            "binding": {
                "prompt": binding.prompt,
                "requiredSkills": binding.required_skills,
                "stageSkills": binding.stage_skills,
                "pipeline": binding.pipeline,
                "modelId": binding.model_id,
                "reasoningId": binding.reasoning_id,
                "autoStart": binding.auto_start,
                "subtreeRunEnabled": binding.subtree_run_enabled,
            },
        });
        observed.sort_all_objects();
        let mut digest = Sha256::new();
        digest.update(b"ticketry-board-workflow-policy\0");
        digest.update(observed.to_string().as_bytes());
        format!("{:x}", digest.finalize())
    }
}

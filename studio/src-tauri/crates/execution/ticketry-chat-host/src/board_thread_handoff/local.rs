//! Exact local destination project and source idle checks.

use std::path::Path;

use serde_json::{json, Value};

use crate::{
    remote_chat_view::{valid_environment_id, valid_thread_id},
    t3_project::ensure_project,
    thread_snapshot::{RequestStatus, SnapshotProjection},
    AttachedHost, ChatEndpoint,
};

impl AttachedHost {
    /// Resolve the T3 project for a canonical local Module folder.
    /// The caller transfers the project ID and keeps its folder path local.
    pub async fn ensure_board_destination_project(
        &self,
        environment_id: &str,
        canonical_module_root: &Path,
    ) -> Result<String, String> {
        let path_error = "The destination Module folder must be a canonical local directory.";
        let canonical = canonical_module_root
            .canonicalize()
            .map_err(|_| path_error)?;
        if !canonical.is_dir() || canonical.as_os_str() != canonical_module_root.as_os_str() {
            return Err(path_error.into());
        }
        let root = canonical.to_str().ok_or(path_error)?;
        let endpoint = self
            .endpoint()
            .ok_or("The local My T3 Code connection is unavailable.")?;
        if !valid_environment_id(environment_id)
            || endpoint.environment_id() != environment_id
            || endpoint.loopback_http_port().is_none()
            || !endpoint.environment_is_current().await
        {
            return Err("The local My T3 Code environment could not be verified.".into());
        }
        let project = ensure_project(
            endpoint.origin(),
            &endpoint.bearer_token(),
            environment_id,
            root,
        )
        .await
        .map_err(|_| "The destination T3 Code project could not be prepared.")?;
        if !super::valid_project_id(&project) {
            return Err("T3 Code returned an invalid destination project identity.".into());
        }
        Ok(project)
    }

    /// Require an open exact thread and a settled state for every turn and request.
    pub async fn board_thread_is_idle(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<bool, String> {
        if !valid_environment_id(environment_id) || !valid_thread_id(thread_id) {
            return Err("The source T3 Code chat identity is invalid.".into());
        }
        let (rpc, endpoint) = self
            .open_peer_rpc()
            .await
            .map_err(|_| "The local My T3 Code connection is unavailable.")?;
        if endpoint.environment_id() != environment_id || endpoint.loopback_http_port().is_none() {
            return Err("The local My T3 Code environment could not be verified.".into());
        }
        let value = rpc
            .call(
                "orchestration.getThreadProjection",
                json!({ "threadId": thread_id }),
            )
            .await
            .map_err(|_| "The source T3 Code chat could not be checked.")?;
        Ok(is_idle(value, thread_id))
    }
}

fn is_idle(value: Value, thread_id: &str) -> bool {
    let thread = &value["thread"];
    if thread["id"].as_str() != Some(thread_id)
        || thread.get("archivedAt") != Some(&Value::Null)
        || thread
            .get("deletedAt")
            .is_some_and(|value| !value.is_null())
        || thread
            .get("handoff")
            .is_some_and(|handoff| !handoff.is_null() && handoff["state"] != "failed")
        || !value["runs"].is_array()
        || !value["runtimeRequests"].is_array()
    {
        return false;
    }
    let Ok(snapshot) = serde_json::from_value::<SnapshotProjection>(value) else {
        return false;
    };
    snapshot.runs.iter().all(|run| run.status.is_final())
        && snapshot.runtime_requests.iter().all(|request| {
            matches!(
                request.status,
                RequestStatus::Resolved | RequestStatus::Cancelled
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_open_thread_with_final_runs_and_requests_is_idle() {
        let idle = json!({
            "thread": {"id": "source", "archivedAt": null},
            "runs": [{"id": "run", "status": "completed"}],
            "runtimeRequests": [{"id": "prompt", "status": "resolved"}],
        });
        assert!(is_idle(idle.clone(), "source"));
        assert!(!is_idle(idle.clone(), "another"));
        for (pointer, replacement) in [
            ("/thread/archivedAt", json!("2026-12-10T00:00:00Z")),
            ("/runs/0/status", json!("new_status")),
            ("/runtimeRequests/0/status", json!("pending")),
            ("/runtimeRequests", Value::Null),
        ] {
            let mut changed = idle.clone();
            *changed.pointer_mut(pointer).unwrap() = replacement;
            assert!(!is_idle(changed, "source"));
        }
    }
}

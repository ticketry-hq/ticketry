//! The T3 project a launch folder belongs to, found or created once.
//!
//! `launchThread` needs a `projectId`. A project is found by its workspace
//! root in `GET /api/projects`; when none exists one is created with
//! `POST /api/projects/mutate` `{type: "project.create", …}` (t3@0.1.14). The
//! project id is Ticketry's choice and deterministic per environment and
//! folder, so a retry after a lost reply names the same project and can never
//! create a second one; a fresh command id per attempt keeps a rejected
//! attempt from poisoning the next.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;

const PROJECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a project could not be found or created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProjectError {
    /// No answer; the outcome may be unknown.
    Transport(String),
    /// T3 answered and refused.
    Rejected(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectRow {
    id: String,
    #[serde(default)]
    workspace_root: Option<String>,
    #[serde(default)]
    deleted_at: Option<Value>,
}

/// The project id Ticketry uses for `workspace_root` in `environment_id`.
pub(crate) fn project_id_for(environment_id: &str, workspace_root: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"ticketry-t3-project\0");
    hash.update(environment_id.as_bytes());
    hash.update([0]);
    hash.update(workspace_root.as_bytes());
    uuid_text(&hash.finalize())
}

/// Formats the first 16 bytes of a digest as a version-4-shaped UUID.
pub(crate) fn uuid_text(digest: &[u8]) -> String {
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The `project.create` body for `workspace_root`.
pub(crate) fn project_create(command_id: &str, project_id: &str, workspace_root: &str) -> Value {
    let title = std::path::Path::new(workspace_root)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Ticketry");
    json!({
        "type": "project.create",
        "commandId": command_id,
        "projectId": project_id,
        "title": title,
        "workspaceRoot": workspace_root,
        "createWorkspaceRootIfMissing": false,
        "defaultModelSelection": null,
    })
}

/// The live project rooted at `workspace_root`, if T3 lists one.
fn find_project(projects: &Value, workspace_root: &str) -> Option<String> {
    let rows = projects
        .get("projects")
        .and_then(Value::as_array)
        .or_else(|| projects.as_array())?;
    rows.iter()
        .filter_map(|row| serde_json::from_value::<ProjectRow>(row.clone()).ok())
        .find(|row| {
            row.workspace_root.as_deref() == Some(workspace_root)
                && row.deleted_at.as_ref().is_none_or(Value::is_null)
        })
        .map(|row| row.id)
}

/// Finds the project for `workspace_root`, else creates it with Ticketry's id.
pub(crate) async fn ensure_project(
    origin: &str,
    bearer: &BearerToken,
    environment_id: &str,
    workspace_root: &str,
) -> Result<String, ProjectError> {
    let client = client()?;
    if let Some(id) = find_project(&list(&client, origin, bearer).await?, workspace_root) {
        return Ok(id);
    }
    let project_id = project_id_for(environment_id, workspace_root);
    let command_id = uuid::Uuid::new_v4().to_string();
    let body = project_create(&command_id, &project_id, workspace_root);
    let (status, answer) = post(&client, origin, bearer, &body).await?;
    if (200..300).contains(&status) {
        return Ok(answer
            .as_ref()
            .and_then(|answer| answer.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or(project_id));
    }
    // A create that raced another (or a lost reply) left the project in place.
    if let Some(id) = find_project(&list(&client, origin, bearer).await?, workspace_root) {
        return Ok(id);
    }
    Err(refusal(status, answer))
}

/// Only a validation or conflict answer T3 could explain is a refusal. A
/// server error, an auth or rate answer, a timeout or a body that is not
/// JSON leaves the outcome unknown, so the launch stays pending.
fn refusal(status: u16, answer: Option<Value>) -> ProjectError {
    match answer {
        Some(answer) if matches!(status, 400 | 404 | 409 | 422) && answer.is_object() => {
            ProjectError::Rejected(rejection_message(&answer))
        }
        _ => ProjectError::Transport(format!("project create answered {status}")),
    }
}

fn rejection_message(answer: &Value) -> String {
    answer
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("T3 refused to create the project")
        .to_owned()
}

fn client() -> Result<reqwest::Client, ProjectError> {
    reqwest::Client::builder()
        .timeout(PROJECT_TIMEOUT)
        .build()
        .map_err(|error| ProjectError::Transport(error.to_string()))
}

async fn list(
    client: &reqwest::Client,
    origin: &str,
    bearer: &BearerToken,
) -> Result<Value, ProjectError> {
    let response = client
        .get(format!("{origin}/api/projects"))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
        .map_err(|error| ProjectError::Transport(error.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(ProjectError::Transport(format!(
            "project list answered {}",
            response.status().as_u16()
        )));
    }
    response
        .json()
        .await
        .map_err(|error| ProjectError::Transport(error.without_url().to_string()))
}

async fn post(
    client: &reqwest::Client,
    origin: &str,
    bearer: &BearerToken,
    body: &Value,
) -> Result<(u16, Option<Value>), ProjectError> {
    let response = client
        .post(format!("{origin}/api/projects/mutate"))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .json(body)
        .send()
        .await
        .map_err(|error| ProjectError::Transport(error.without_url().to_string()))?;
    let status = response.status().as_u16();
    let answer = response.json().await.ok();
    Ok((status, answer))
}

#[cfg(test)]
#[path = "t3_project_tests.rs"]
mod tests;

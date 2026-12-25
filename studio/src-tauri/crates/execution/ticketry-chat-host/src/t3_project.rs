//! The T3 project a launch folder belongs to, found or created once.
//!
//! `launchThread` needs a `projectId`. A project is found by its workspace
//! root in `GET /api/projects`; when none exists one is created with
//! `POST /api/projects/mutate` `{type: "project.create", …}` (t3@0.1.14).
//!
//! Every create carries new ids. T3 keeps a deleted project's id for good and
//! refuses to use it again, so an id derived from the folder would leave a
//! folder whose project was deleted with no way to start a chat. A second
//! project cannot come of it: T3 allows one live project per folder, and a
//! create refused because another got there first finds that one.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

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

/// Finds the live project for `workspace_root`, else creates it.
pub(crate) async fn ensure_project(
    origin: &str,
    bearer: &BearerToken,
    workspace_root: &str,
) -> Result<String, ProjectError> {
    let client = client()?;
    if let Some(id) = find_project(&list(&client, origin, bearer).await?, workspace_root) {
        return Ok(id);
    }
    let project_id = uuid::Uuid::new_v4().to_string();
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
    Err(refusal(status, answer, workspace_root))
}

/// Only a validation or conflict answer T3 could explain is a refusal. A
/// server error, an auth or rate answer, a timeout or a body that is not
/// JSON leaves the outcome unknown, so the launch stays pending.
fn refusal(status: u16, answer: Option<Value>, workspace_root: &str) -> ProjectError {
    match answer {
        Some(answer) if matches!(status, 400 | 404 | 409 | 422) && answer.is_object() => {
            ProjectError::Rejected(rejection_message(&answer, workspace_root))
        }
        _ => ProjectError::Transport(format!("project create answered {status}")),
    }
}

/// T3 names a project refusal by `reason` alone, without a `message`.
fn rejection_message(answer: &Value, workspace_root: &str) -> String {
    let reason = ["message", "reason"]
        .iter()
        .find_map(|field| answer.get(field).and_then(Value::as_str))
        .unwrap_or("no reason given");
    format!(
        "T3 Code did not add {workspace_root} as a project ({reason}). \
         Add the folder in T3 Code, then try again."
    )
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

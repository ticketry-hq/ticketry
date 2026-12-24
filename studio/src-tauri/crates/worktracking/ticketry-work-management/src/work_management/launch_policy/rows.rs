use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use super::LaunchPolicyError;
use ticketry_entities::{issue, issue_type, launch_binding, project, state};

pub(super) struct PolicyReader<'a> {
    database: &'a DatabaseConnection,
}

impl<'a> PolicyReader<'a> {
    pub(super) fn new(database: &'a DatabaseConnection) -> Self {
        Self { database }
    }

    pub(super) async fn task(&self, task_id: &str) -> Result<TaskRow, LaunchPolicyError> {
        let issue = issue::Entity::find_by_id(compact_uuid(task_id))
            .filter(issue::Column::Type.eq("task"))
            .filter(issue::Column::IsArchived.eq(false))
            .one(self.database)
            .await?
            .ok_or_else(|| LaunchPolicyError::rejected("task_not_found", "Task not found."))?;
        let kind = issue_type::Entity::find_by_id(&issue.issue_type_id)
            .one(self.database)
            .await?
            .ok_or_else(|| LaunchPolicyError::rejected("task_not_found", "Task type not found."))?;
        if project::Entity::find_by_id(&issue.project_id)
            .one(self.database)
            .await?
            .is_none()
        {
            return Err(LaunchPolicyError::rejected(
                "task_not_found",
                "Task project not found.",
            ));
        }
        Ok(TaskRow {
            id: issue.id,
            project_id: issue.project_id,
            issue_type_id: issue.issue_type_id,
            state_id: issue.state_id,
            parent_id: issue.parent_id,
            module_id: issue.module_id,
            workflow_revision: kind.workflow_revision,
        })
    }

    pub(super) async fn parent_of(
        &self,
        issue_id: &str,
    ) -> Result<Option<String>, LaunchPolicyError> {
        Ok(issue::Entity::find_by_id(issue_id)
            .one(self.database)
            .await?
            .and_then(|issue| issue.parent_id))
    }

    pub(super) async fn task_type(
        &self,
        project_id: &str,
        issue_type_id: &str,
    ) -> Result<issue_type::Model, LaunchPolicyError> {
        issue_type::Entity::find_by_id(compact_uuid(issue_type_id))
            .filter(issue_type::Column::ProjectId.eq(compact_uuid(project_id)))
            .filter(issue_type::Column::Level.eq("task"))
            .one(self.database)
            .await?
            .ok_or_else(|| LaunchPolicyError::rejected("task_not_found", "Task type not found."))
    }

    pub(super) async fn binding(
        &self,
        issue_type_id: &str,
        state_id: &str,
    ) -> Result<Option<BindingRow>, LaunchPolicyError> {
        Ok(launch_binding::Entity::find()
            .filter(launch_binding::Column::IssueTypeId.eq(issue_type_id))
            .filter(launch_binding::Column::StateId.eq(compact_uuid(state_id)))
            .one(self.database)
            .await?
            .map(BindingRow::from))
    }

    pub(super) async fn launch_state(
        &self,
        project_id: &str,
        state_id: &str,
    ) -> Result<state::Model, LaunchPolicyError> {
        state::Entity::find_by_id(compact_uuid(state_id))
            .filter(state::Column::ProjectId.eq(compact_uuid(project_id)))
            .one(self.database)
            .await?
            .ok_or_else(|| {
                LaunchPolicyError::rejected(
                    "launch_context_incomplete",
                    "The workflow state selected for launch is unavailable.",
                )
            })
    }
}

pub(super) fn compact_uuid(value: &str) -> String {
    value.replace('-', "")
}

pub(super) fn canonical_uuid(value: &str) -> String {
    uuid::Uuid::parse_str(value)
        .map(|identifier| identifier.to_string())
        .unwrap_or_else(|_| value.to_owned())
}

pub(super) struct TaskRow {
    pub(super) id: String,
    pub(super) project_id: String,
    pub(super) issue_type_id: String,
    pub(super) state_id: Option<String>,
    pub(super) parent_id: Option<String>,
    pub(super) module_id: Option<String>,
    pub(super) workflow_revision: i32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct BindingRow {
    pub(super) id: i64,
    pub(super) prompt: String,
    pub(super) required_skills: String,
    pub(super) stage_skills: String,
    pub(super) pipeline: Option<serde_json::Value>,
    pub(super) profile: Option<String>,
    pub(super) model_id: Option<String>,
    pub(super) reasoning_id: Option<String>,
    pub(super) auto_start: bool,
    pub(super) subtree_run_enabled: bool,
}

impl From<launch_binding::Model> for BindingRow {
    fn from(row: launch_binding::Model) -> Self {
        Self {
            id: row.id,
            prompt: row.prompt,
            required_skills: row.required_skills.to_string(),
            stage_skills: row.stage_skills.to_string(),
            pipeline: row.pipeline,
            profile: row.profile,
            model_id: row.model_id,
            reasoning_id: row.reasoning_id,
            auto_start: row.auto_start,
            subtree_run_enabled: row.subtree_run_enabled,
        }
    }
}

pub(crate) fn snapshot_binding(
    binding: launch_binding::Model,
) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::to_value(BindingRow::from(binding))
}

impl BindingRow {
    /// A stage nobody configured: no instructions, no model of its own.
    pub(super) fn none() -> Self {
        Self {
            id: 0,
            prompt: String::new(),
            required_skills: "[]".into(),
            stage_skills: "[]".into(),
            pipeline: None,
            profile: None,
            model_id: None,
            reasoning_id: None,
            auto_start: false,
            subtree_run_enabled: false,
        }
    }

    pub(super) fn has_policy(&self) -> bool {
        !self.prompt.is_empty()
            || self.model_id.is_some()
            || self.profile.is_some()
            || self.reasoning_id.is_some()
            || self.required_skills != "[]"
            || self.stage_skills != "[]"
    }
}

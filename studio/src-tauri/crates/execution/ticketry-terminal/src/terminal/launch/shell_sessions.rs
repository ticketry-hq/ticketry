//! Plain login shells for a module or a Work Item, scoped from their rows.

use sea_orm::EntityTrait;

use ticketry_entities::{issue, session};
use ticketry_launch::{CreateTerminalSession, TerminalLaunchError, TerminalLaunchErrorCode};

use super::service::{compact, storage, TerminalLaunchService};

impl TerminalLaunchService {
    /// Create a module-scoped login shell from the only identities a client is
    /// allowed to choose. Project and launch routing come from the module row.
    pub async fn create_module_shell(
        &self,
        client_request_id: String,
        module_id: String,
        columns: u16,
        rows: u16,
    ) -> Result<session::Model, TerminalLaunchError> {
        let module = issue::Entity::find_by_id(compact(&module_id))
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|row| !row.is_archived && row.r#type == "module")
            .ok_or_else(|| {
                TerminalLaunchError::new(
                    TerminalLaunchErrorCode::InvalidRequest,
                    "The shell module is unavailable.",
                )
            })?;
        self.create(CreateTerminalSession {
            chat_environment_id: None,
            client_request_id,
            project_id: module.project_id,
            issue_id: module.id.clone(),
            module_id: module.id.clone(),
            target_id: module.id.clone(),
            kind: ticketry_launch::TerminalLaunchKind::Shell,
            provider: None,
            profile: None,
            model: None,
            reasoning: None,
            policy_reference: None,
            prompt: None,
            resume_from_agent_run_id: None,
            automation_attempt_id: None,
            required_skills: Vec::new(),
            stage_skills: Vec::new(),
            working_directory_identity: format!("module:{}", compact(&module.id)),
            design_directory_identity: None,
            document_relative_path: None,
            host: None,
            columns,
            rows,
        })
        .await
    }

    /// A plain login shell for one Work Item, opened in that item's worktree.
    /// Project and module ancestry come from the Work Item row, never the
    /// caller, so the shell lands exactly where that item's agent runs do.
    pub async fn create_task_shell(
        &self,
        client_request_id: String,
        issue_id: String,
        module_id: String,
        columns: u16,
        rows: u16,
    ) -> Result<session::Model, TerminalLaunchError> {
        let issue = issue::Entity::find_by_id(compact(&issue_id))
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|row| !row.is_archived && row.r#type != "module")
            .ok_or_else(|| {
                TerminalLaunchError::new(
                    TerminalLaunchErrorCode::InvalidRequest,
                    "The shell Work Item is unavailable.",
                )
            })?;
        // The caller's module is checked against the Work Item's own
        // ancestry by the same invariant every task launch passes.
        self.create(CreateTerminalSession {
            chat_environment_id: None,
            client_request_id,
            project_id: issue.project_id,
            issue_id: issue.id.clone(),
            module_id,
            target_id: issue.id.clone(),
            kind: ticketry_launch::TerminalLaunchKind::TaskShell,
            provider: None,
            profile: None,
            model: None,
            reasoning: None,
            policy_reference: None,
            prompt: None,
            resume_from_agent_run_id: None,
            automation_attempt_id: None,
            required_skills: Vec::new(),
            stage_skills: Vec::new(),
            working_directory_identity: format!("task:{}", compact(&issue.id)),
            design_directory_identity: None,
            document_relative_path: None,
            host: None,
            columns,
            rows,
        })
        .await
    }
}

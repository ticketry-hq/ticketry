//! Prove a launch request's module, target, and workspace match its scope.

use sea_orm::EntityTrait;

use ticketry_entities::issue;
use ticketry_launch::{CreateTerminalSession, TerminalLaunchError, TerminalLaunchErrorCode};

use super::service::{compact, storage, TerminalLaunchService};

impl TerminalLaunchService {
    pub(super) async fn validate_scope(
        &self,
        request: &CreateTerminalSession,
    ) -> Result<(), TerminalLaunchError> {
        match request.kind {
            ticketry_launch::TerminalLaunchKind::Planning
            | ticketry_launch::TerminalLaunchKind::Instant
            | ticketry_launch::TerminalLaunchKind::Shell => {
                let submitted = issue::Entity::find_by_id(compact(&request.issue_id))
                    .one(&self.database)
                    .await
                    .map_err(storage)?
                    .ok_or_else(|| {
                        TerminalLaunchError::new(
                            TerminalLaunchErrorCode::InvalidRequest,
                            "The terminal launch scope is unavailable.",
                        )
                    })?;
                let module_id = if !submitted.is_archived && submitted.r#type == "module" {
                    submitted.id.clone()
                } else {
                    ticketry_workspace_runtime::resolve_worktree_owner(
                        &self.database,
                        &request.issue_id,
                    )
                    .await
                    .map_err(|_| {
                        TerminalLaunchError::new(
                            TerminalLaunchErrorCode::InvalidRequest,
                            "The terminal launch scope has no module owner.",
                        )
                    })?
                    .module_id
                    .ok_or_else(|| {
                        TerminalLaunchError::new(
                            TerminalLaunchErrorCode::InvalidRequest,
                            "The terminal launch scope has no module owner.",
                        )
                    })?
                };
                if compact(&module_id) != compact(&request.module_id)
                    || compact(&submitted.project_id) != compact(&request.project_id)
                {
                    return Err(TerminalLaunchError::new(
                        TerminalLaunchErrorCode::InvalidRequest,
                        "The terminal launch module does not match its project.",
                    ));
                }
            }
            ticketry_launch::TerminalLaunchKind::Task
            | ticketry_launch::TerminalLaunchKind::DocumentChat
            | ticketry_launch::TerminalLaunchKind::Automation
            | ticketry_launch::TerminalLaunchKind::TaskShell => {
                let owner = ticketry_workspace_runtime::resolve_worktree_owner(
                    &self.database,
                    &request.issue_id,
                )
                .await
                .map_err(|_| {
                    TerminalLaunchError::new(
                        TerminalLaunchErrorCode::InvalidRequest,
                        "The terminal launch Work Item is unavailable.",
                    )
                })?;
                if owner.module_id.as_deref().map(compact).as_deref()
                    != Some(compact(&request.module_id).as_str())
                {
                    return Err(TerminalLaunchError::new(
                        TerminalLaunchErrorCode::InvalidRequest,
                        "The terminal launch module does not own its Work Item.",
                    ));
                }
            }
        }
        let expected_target = match request.kind {
            ticketry_launch::TerminalLaunchKind::Task
            | ticketry_launch::TerminalLaunchKind::Automation
            | ticketry_launch::TerminalLaunchKind::TaskShell => compact(&request.issue_id),
            ticketry_launch::TerminalLaunchKind::Planning
            | ticketry_launch::TerminalLaunchKind::Instant
            | ticketry_launch::TerminalLaunchKind::Shell => compact(&request.module_id),
            ticketry_launch::TerminalLaunchKind::DocumentChat => compact(&request.target_id),
        };
        if compact(&request.target_id) != expected_target {
            return Err(TerminalLaunchError::new(
                TerminalLaunchErrorCode::InvalidRequest,
                "The terminal launch target does not match its scope.",
            ));
        }
        let expected_workspace = match request.kind {
            ticketry_launch::TerminalLaunchKind::Task
            | ticketry_launch::TerminalLaunchKind::Automation
            | ticketry_launch::TerminalLaunchKind::TaskShell => {
                format!("task:{}", compact(&request.issue_id))
            }
            ticketry_launch::TerminalLaunchKind::Planning
            | ticketry_launch::TerminalLaunchKind::Instant
            | ticketry_launch::TerminalLaunchKind::Shell => {
                format!("module:{}", compact(&request.module_id))
            }
            ticketry_launch::TerminalLaunchKind::DocumentChat => {
                format!("document:{}", compact(&request.target_id))
            }
        };
        if request.working_directory_identity != expected_workspace {
            return Err(TerminalLaunchError::new(
                TerminalLaunchErrorCode::InvalidRequest,
                "The terminal launch workspace identity does not match its scope.",
            ));
        }
        Ok(())
    }
}

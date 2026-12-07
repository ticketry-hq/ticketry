//! The folder a launch's Agent Run records as its working directory.
//!
//! Task and Automation runs record their Work Item's worktree, as before; a
//! terminal run of any other kind records none, because its runtime resolves
//! the folder itself. A chat run has no runtime of Ticketry's to do that, so
//! every chat run records the folder its scope resolves to, and a chat launch
//! with no usable folder is refused before anything is written.

use ticketry_launch::{
    CreateTerminalSession, LaunchPathsRequest, LaunchPathsService, LaunchScope,
    TerminalLaunchError, TerminalLaunchErrorCode, TerminalLaunchKind,
};
use ticketry_runs::RunHostKind;

use super::TerminalLaunchService;

fn scope(kind: TerminalLaunchKind, chat: bool) -> Option<LaunchScope> {
    match kind {
        TerminalLaunchKind::Task | TerminalLaunchKind::Automation => Some(LaunchScope::Task),
        TerminalLaunchKind::Instant if chat => Some(LaunchScope::Instant),
        TerminalLaunchKind::Planning if chat => Some(LaunchScope::Plan),
        TerminalLaunchKind::DocumentChat if chat => Some(LaunchScope::Docchat),
        _ => None,
    }
}

impl TerminalLaunchService {
    pub(super) async fn working_directory(
        &self,
        request: &CreateTerminalSession,
    ) -> Result<Option<String>, TerminalLaunchError> {
        let chat = request.host == Some(RunHostKind::T3Thread);
        let Some(scope) = scope(request.kind, chat) else {
            return Ok(None);
        };
        let task_id = (scope == LaunchScope::Task).then(|| request.issue_id.clone());
        let document_id = (scope == LaunchScope::Docchat).then(|| request.target_id.clone());
        let folder = LaunchPathsService::new(self.database.clone())
            .resolve(LaunchPathsRequest {
                version: 1,
                scope,
                agent_run_id: request.agent_run_id(),
                project_id: request.project_id.clone(),
                module_id: Some(request.module_id.clone()),
                task_id,
                document_id,
            })
            .await
            .ok()
            .and_then(|paths| paths.working_directory);
        if chat && folder.is_none() {
            return Err(TerminalLaunchError::new(
                TerminalLaunchErrorCode::UnusableFolder,
                "The chat has no usable folder to run in.",
            ));
        }
        Ok(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_chat_runs_resolve_a_folder_outside_task_scope() {
        assert_eq!(
            scope(TerminalLaunchKind::Task, false),
            Some(LaunchScope::Task)
        );
        assert_eq!(scope(TerminalLaunchKind::Instant, false), None);
        assert_eq!(
            scope(TerminalLaunchKind::Instant, true),
            Some(LaunchScope::Instant)
        );
        assert_eq!(scope(TerminalLaunchKind::Shell, true), None);
    }
}

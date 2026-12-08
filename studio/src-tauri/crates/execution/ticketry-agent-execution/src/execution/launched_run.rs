//! The run a launch delivery started or continued, whichever host it lives
//! on. A terminal run has a session row; a chat run has none, so callers
//! read this instead of the session.

use ticketry_entities::session;
use ticketry_runs::RunHostKind;
use ticketry_terminal::LaunchedChatRun;

/// The run one delivered decision reached.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchedRun {
    pub agent_run_id: String,
    /// The provider slug the run recorded, when it recorded one.
    pub provider: Option<String>,
    pub host: RunHostKind,
}

impl LaunchedRun {
    /// A terminal run, from its session row.
    pub fn from_session(session: &session::Model) -> Self {
        Self {
            agent_run_id: session.agent_run_id.clone(),
            provider: session.agent.clone(),
            host: RunHostKind::Terminal,
        }
    }
}

impl From<LaunchedChatRun> for LaunchedRun {
    /// A chat run, from what the chat host took.
    fn from(run: LaunchedChatRun) -> Self {
        Self {
            agent_run_id: run.agent_run_id,
            provider: Some(run.provider),
            host: RunHostKind::T3Thread,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_a_chat_run_names_the_chat_host() {
        assert_eq!(
            LaunchedRun::from(LaunchedChatRun {
                agent_run_id: "run-2".into(),
                provider: "claude".into(),
            }),
            LaunchedRun {
                agent_run_id: "run-2".into(),
                provider: Some("claude".into()),
                host: RunHostKind::T3Thread,
            }
        );
    }

    #[test]
    fn from_session_copies_the_agent_and_run() {
        let session = session::Model {
            agent_run_id: "run-1".to_owned(),
            tmux_session_name: "ticketry-run-1".to_owned(),
            task_id: "task".to_owned(),
            module_id: "module".to_owned(),
            project_id: "project".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            terminated_at: None,
            scope: "task".to_owned(),
            doc_rel_path: None,
            runtime_cleanup_pending: false,
            runtime_namespace: None,
            output_identity: None,
            output_sequence: 0,
            last_output_at: None,
            agent: Some("codex".to_owned()),
        };
        assert_eq!(
            LaunchedRun::from_session(&session),
            LaunchedRun {
                agent_run_id: "run-1".into(),
                provider: Some("codex".into()),
                host: RunHostKind::Terminal,
            }
        );
    }
}

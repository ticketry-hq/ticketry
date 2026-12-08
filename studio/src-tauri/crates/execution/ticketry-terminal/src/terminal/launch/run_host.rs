//! [`TerminalRunHost`]: terminals as a [`RunHost`].
//!
//! Terminal launches keep their own path (`terminal_session_create`), so this
//! adapter never prepares or starts anything. It lists a Work Item's live
//! terminal runs (matching either spelling of the Work Item id) and answers
//! a run's standing from its session row; ending a terminal run stays with
//! the terminal cleanup service.

use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::session;
use ticketry_launch::{ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding};
use ticketry_runs::{work_item_id_forms, LaunchPreparationParticipant};

/// The terminal host.
#[derive(Clone, Debug)]
pub struct TerminalRunHost {
    database: DatabaseConnection,
}

impl TerminalRunHost {
    pub fn new(database: DatabaseConnection) -> Self {
        Self { database }
    }
}

#[async_trait]
impl RunHost for TerminalRunHost {
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Err(RunHostError::Unsupported)
    }

    async fn start(&self, _request: ChatStartRequest) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }

    async fn end_and_confirm(&self, _agent_run_id: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }

    async fn live_runs(&self, work_item_id: &str) -> Result<Vec<String>, RunHostError> {
        Ok(session::Entity::find()
            .filter(session::Column::TaskId.is_in(work_item_id_forms(work_item_id)))
            .filter(session::Column::TerminatedAt.is_null())
            .all(&self.database)
            .await
            .map_err(storage)?
            .into_iter()
            .map(|row| row.agent_run_id)
            .collect())
    }

    /// Live while its session is open, Ending while a verified kill is still
    /// owed, else Ended. A run with no terminal session is not this host's.
    async fn standing(&self, agent_run_id: &str) -> Result<RunStanding, RunHostError> {
        let session = session::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .ok_or(RunHostError::Unsupported)?;
        Ok(if session.terminated_at.is_none() {
            RunStanding::Live
        } else if session.runtime_cleanup_pending {
            RunStanding::Ending
        } else {
            RunStanding::Ended
        })
    }

    /// Terminal follow-ups are typed by the handoff path, not keyed here.
    async fn deliver(
        &self,
        _agent_run_id: &str,
        _text: &str,
        _key: &str,
    ) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

fn storage(error: sea_orm::DbErr) -> RunHostError {
    RunHostError::Storage {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_terminal_host_never_starts_a_launch() {
        let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let host = TerminalRunHost::new(database);
        assert!(host.preparation_participant().is_err());
        assert_eq!(
            host.start(ChatStartRequest {
                agent_run_id: "r".into(),
                effect_id: "e".into(),
                lease_owner: "o".into(),
                project_id: "p".into(),
                worktree_path: "/w".into(),
                provider: "claude".into(),
                model: None,
                prompt: "hi".into(),
                ticket: None,
            })
            .await,
            Err(RunHostError::Unsupported)
        );
    }
}

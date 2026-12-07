//! [`TerminalRunHost`]: terminals as a [`RunHost`].
//!
//! Terminal launches keep their own path (`terminal_session_create`), so this
//! adapter never prepares or starts anything. It lists a Work Item's live
//! terminal runs for the host-neutral callers later phases add; ending a
//! terminal run stays with the terminal cleanup service until those callers
//! exist.

use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::session;
use ticketry_launch::{ChatStartRequest, RunHost, RunHostError};
use ticketry_runs::LaunchPreparationParticipant;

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
            .filter(session::Column::TaskId.eq(work_item_id))
            .filter(session::Column::TerminatedAt.is_null())
            .all(&self.database)
            .await
            .map_err(|error| RunHostError::Storage {
                message: error.to_string(),
            })?
            .into_iter()
            .map(|row| row.agent_run_id)
            .collect())
    }

    async fn deliver(&self, _agent_run_id: &str, _text: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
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

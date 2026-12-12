use std::path::Path;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_board_link::EstablishedPair;
use ticketry_chat_host::AttachedHost;
use ticketry_entities::agent_run;
use ticketry_runs::RunHostKind;
use ticketry_workspace_runtime::{
    MoveCodeError, MoveCodePeer, MoveCodeTransfer, MoveDestination, WorktreeOperations,
};

use super::super::move_links::{links, MoveRoute};
use super::super::{BoardCommand, BoardCommandOutcome};
use super::{
    active_participants, matches_transfer, same_id, ConfirmedBy, ConfirmedMoveCode, ReceiveMoveCode,
};
use crate::desktop::board_move_source_journal::SourceMoveJournal;

/// The source adapter for one already-authorized conversation Move.
pub(in crate::desktop) struct BoardMoveCodePeer<'a> {
    pub(in crate::desktop) permit: &'a ConfirmedMoveCode,
    pub(in crate::desktop) database: &'a DatabaseConnection,
    pub(in crate::desktop) data_directory: &'a Path,
    pub(in crate::desktop) host: &'a AttachedHost,
    pub(in crate::desktop) environment: &'a str,
    pub(in crate::desktop) journal: Option<&'a SourceMoveJournal>,
}

impl BoardMoveCodePeer<'_> {
    pub(in crate::desktop) async fn transfer(
        &self,
        worktrees: &WorktreeOperations,
    ) -> Result<MoveCodeTransfer, MoveCodeError> {
        let scope = &self.permit.scope;
        self.authorize(&scope.task_id).await?;
        worktrees
            .move_worktree_code(&scope.operation_id, &scope.task_id, self)
            .await
    }

    pub(in crate::desktop) async fn authorize(
        &self,
        task_id: &str,
    ) -> Result<agent_run::Model, MoveCodeError> {
        let scope = &self.permit.scope;
        if !scope.valid()
            || !same_id(task_id, &scope.task_id)
            || self.environment != self.permit.source_environment
        {
            return Err(MoveCodeError::InvalidRequest);
        }
        self.require_destination_environment()?;
        let (local, peer) = active_participants(
            self.database,
            &self.permit.source_mac,
            &self.permit.destination_mac,
        )
        .await?;
        let requester = match self.permit.confirmed_by {
            ConfirmedBy::Source => local,
            ConfirmedBy::Destination => peer,
        };
        if !same_id(&requester.person_id, &scope.requester_person_id) {
            return Err(MoveCodeError::InvalidRequest);
        }
        let runs = agent_run::Entity::find()
            .filter(agent_run::Column::IssueId.is_in(ticketry_runs::work_item_id_forms(task_id)))
            .filter(agent_run::Column::EndedAt.is_null())
            .filter(agent_run::Column::ClosedAt.is_null())
            .all(self.database)
            .await
            .map_err(|_| MoveCodeError::SourceTurnUnverified)?;
        let selected = runs
            .iter()
            .find(|run| {
                same_id(&run.id, &scope.source_run_id)
                    && run.scope == "task"
                    && run.host == RunHostKind::T3_THREAD
                    && run.t3_environment_id.as_deref() == Some(self.environment)
                    && run.t3_thread_id.is_some()
            })
            .ok_or(MoveCodeError::InvalidRequest)?;
        for run in &runs {
            let (Some(environment), Some(thread)) = (
                run.t3_environment_id.as_deref(),
                run.t3_thread_id.as_deref(),
            ) else {
                return Err(MoveCodeError::SourceTurnUnverified);
            };
            if run.host != RunHostKind::T3_THREAD || environment != self.environment {
                return Err(MoveCodeError::SourceTurnUnverified);
            }
            let idle = links(self.host)
                .thread_is_idle(environment, thread)
                .await
                .map_err(|_| MoveCodeError::SourceTurnUnverified)?;
            if !idle {
                return Err(MoveCodeError::SourceTicketInTurn);
            }
        }
        Ok(selected.clone())
    }

    fn require_destination_environment(&self) -> Result<(), MoveCodeError> {
        let enrolled = EstablishedPair::peer_environment(
            self.data_directory,
            &self.permit.source_mac,
            &self.permit.destination_mac,
        )
        .map_err(|_| MoveCodeError::DestinationUnreachable)?;
        if enrolled.as_deref() != Some(self.permit.destination_environment.as_str()) {
            return Err(MoveCodeError::DestinationUnreachable);
        }
        Ok(())
    }

    pub(in crate::desktop) async fn request(
        &self,
        command: BoardCommand,
    ) -> Result<BoardCommandOutcome, MoveCodeError> {
        self.require_destination_environment()?;
        let route = MoveRoute {
            local_environment: self.environment,
            data_directory: self.data_directory,
            local_mac: &self.permit.source_mac,
            peer_mac: &self.permit.destination_mac,
        };
        links(self.host).request(route, &command).await
    }
}

#[async_trait::async_trait]
impl MoveCodePeer for BoardMoveCodePeer<'_> {
    async fn observe(&self, task_id: &str) -> Result<MoveDestination, MoveCodeError> {
        self.authorize(task_id).await?;
        let observed = match self
            .request(BoardCommand::ObserveMoveCode(self.permit.scope.clone()))
            .await?
        {
            BoardCommandOutcome::MoveCodeObserved(observed) => observed?,
            _ => return Err(MoveCodeError::DestinationUnreachable),
        };
        let bound = self
            .journal
            .ok_or(MoveCodeError::InvalidRequest)?
            .bound_transfer(self.permit)
            .map_err(|_| MoveCodeError::InvalidRequest)?;
        match bound {
            Some(transfer)
                if observed == transfer.expected
                    || (observed.worktree_present
                        && !observed.dirty
                        && observed.head.as_deref() == Some(transfer.commit.as_str())
                        && observed.branch.as_deref() == Some(transfer.branch.as_str())
                        && observed.repository == transfer.expected.repository) =>
            {
                // Replay the original observation when the earlier receive
                // already advanced the destination to the bound checksum.
                Ok(transfer.expected)
            }
            Some(_) => Err(MoveCodeError::DestinationConflict(observed)),
            None => Ok(observed),
        }
    }

    async fn before_push(&self, transfer: &MoveCodeTransfer) -> Result<(), MoveCodeError> {
        self.authorize(&transfer.task_id).await?;
        if !matches_transfer(&self.permit.scope, transfer) {
            return Err(MoveCodeError::InvalidRequest);
        }
        self.journal
            .ok_or(MoveCodeError::InvalidRequest)?
            .bind_transfer(self.permit, transfer)
            .map_err(|_| MoveCodeError::SourceChanged)
    }

    async fn push_rejected(&self, transfer: &MoveCodeTransfer) {
        if let Some(journal) = self.journal {
            let _ = journal.release_rejected_push(self.permit, transfer);
        }
    }

    async fn receive(&self, transfer: MoveCodeTransfer) -> Result<(), MoveCodeError> {
        self.authorize(&transfer.task_id).await?;
        if !matches_transfer(&self.permit.scope, &transfer) {
            return Err(MoveCodeError::InvalidRequest);
        }
        match self
            .request(BoardCommand::ReceiveMoveCode(ReceiveMoveCode {
                scope: self.permit.scope.clone(),
                transfer,
            }))
            .await?
        {
            BoardCommandOutcome::MoveCodeReceived(received) => received,
            _ => Err(MoveCodeError::DestinationUnreachable),
        }
    }
}

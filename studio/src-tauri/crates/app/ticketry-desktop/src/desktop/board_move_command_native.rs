use std::{path::PathBuf, sync::Arc};

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, Statement};
use tauri::{Manager, Runtime, Webview};
use ticketry_board_link::EstablishedPair;
use ticketry_chat_host::AttachedHost;
use ticketry_entities::agent_run;
use ticketry_runs::RunHostKind;
use ticketry_workspace_runtime::{MoveCodeError, WorktreeOperations};
use uuid::Uuid;

use super::MoveResult;

#[path = "board_move_targets.rs"]
mod readiness;
use crate::desktop::{
    board_commands::{
        move_code::{ConfirmedBy, ConfirmedMoveCode, MoveCodePermitStore, MoveCodeScope},
        BoardCommand, BoardCommandOutcome, BoardCommandRuntime,
    },
    board_move_source,
    board_readiness::selected_local_host,
    board_transport::{dial_command, is_sharing},
    data_directory::DesktopDataDirectoryOwnership,
    launch_runtime::DesktopLaunchRuntime,
    service_state::DesktopServiceState,
};
pub(super) use readiness::targets;

struct MoveSession<'a> {
    database: &'a DatabaseConnection,
    worktrees: &'a WorktreeOperations,
    terminal_launch: ticketry_terminal::TerminalLaunchService,
    data_directory: PathBuf,
    host: Arc<AttachedHost>,
    local: ticketry_settings::BoardActor,
    environment: String,
}

struct SourceRun {
    mac_id: String,
    environment: String,
    run_id: String,
    ticket: ticketry_work_management::WorkItem,
    inactive: bool,
}

impl<'a> MoveSession<'a> {
    async fn read<R: Runtime>(
        webview: &Webview<R>,
        launch: &'a DesktopLaunchRuntime,
    ) -> Result<Option<Self>, String> {
        let composed = launch.composed_runtime()?;
        let database = composed.commands();
        let Some(local) = ticketry_settings::local_board_actor(database)
            .await
            .map_err(display)?
        else {
            return Ok(None);
        };
        if !is_sharing(database, &local.mac_id).await.map_err(display)? {
            return Ok(None);
        }
        let Ok((host, environment)) = selected_local_host(webview.app_handle()) else {
            return Ok(None);
        };
        let state = webview.state::<DesktopServiceState>();
        let still_attached = state
            .attached_hosts
            .lock()
            .expect("attached host lock poisoned")
            .get(&environment)
            .is_some_and(|active| Arc::ptr_eq(&active.host, &host));
        let Some(worktrees) = composed.worktree_operations().filter(|_| still_attached) else {
            return Ok(None);
        };
        Ok(Some(Self {
            database,
            worktrees,
            terminal_launch: composed.terminal_launch_service(),
            data_directory: webview
                .state::<DesktopDataDirectoryOwnership>()
                .data_directory
                .clone(),
            local,
            environment,
            host,
        }))
    }

    fn runtime(&self) -> BoardCommandRuntime<'_> {
        BoardCommandRuntime {
            database: self.database,
            data_directory: &self.data_directory,
            local_mac: &self.local.mac_id,
            terminal_launch: &self.terminal_launch,
            host: &self.host,
            environment: &self.environment,
            worktrees: Some(self.worktrees),
        }
    }

    fn peer_environment(&self, peer: &str) -> Result<Option<String>, String> {
        EstablishedPair::peer_environment(&self.data_directory, &self.local.mac_id, peer)
            .map_err(display)
    }

    async fn source(&self, run_id: &str) -> Result<Option<SourceRun>, String> {
        let (mac_id, environment, run_id, issue_id, inactive) = if let Ok(id) =
            Uuid::parse_str(run_id)
        {
            let Some(run) = agent_run::Entity::find_by_id(id.simple().to_string())
                .one(self.database)
                .await
                .map_err(display)?
            else {
                return Ok(None);
            };
            if run.scope != "task"
                || run.host != RunHostKind::T3_THREAD
                || run.t3_thread_id.is_none()
                || run.t3_environment_id.as_deref() != Some(self.environment.as_str())
            {
                return Ok(None);
            }
            (
                self.local.mac_id.clone(),
                self.environment.clone(),
                run.id,
                run.issue_id,
                run.ended_at.is_some() || run.closed_at.is_some(),
            )
        } else {
            let Some((mac, source_run)) = run_id
                .strip_prefix("board:")
                .and_then(|id| id.split_once(':'))
                .and_then(|(mac, run)| Uuid::parse_str(run).ok().map(|run| (mac, run)))
            else {
                return Ok(None);
            };
            if mac == self.local.mac_id
                || !crate::desktop::board_transport::active_mac(self.database, mac)
                    .await
                    .map_err(display)?
            {
                return Ok(None);
            }
            let Some(environment) = self.peer_environment(mac)? else {
                return Ok(None);
            };
            let source_run = source_run.simple().to_string();
            // Closed chats stay addressable here for an exact Move replay.
            // Target readiness and source launch authorization require a live run.
            let Some(row) = self
                .database
                .query_one_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "SELECT issue_id, (ended_at IS NOT NULL OR closed_at IS NOT NULL) AS inactive
                 FROM board_run_presence WHERE board_mac_id = ? AND run_id = ?
                 AND host = ? AND t3_environment_id = ? AND t3_thread_id <> ''",
                    [
                        mac.into(),
                        source_run.as_str().into(),
                        RunHostKind::T3_THREAD.into(),
                        environment.as_str().into(),
                    ],
                ))
                .await
                .map_err(display)?
            else {
                return Ok(None);
            };
            (
                mac.to_owned(),
                environment,
                source_run,
                row.try_get("", "issue_id").map_err(display)?,
                row.try_get("", "inactive").map_err(display)?,
            )
        };
        let Some(ticket) = ticketry_work_management::work_item(self.database, &issue_id)
            .await
            .map_err(display)?
            .filter(|ticket| !ticket.is_archived && ticket.module_id.is_some())
        else {
            return Ok(None);
        };
        Ok(Some(SourceRun {
            mac_id,
            environment,
            run_id,
            ticket,
            inactive,
        }))
    }

    async fn permit(
        &self,
        operation_id: Uuid,
        source: &SourceRun,
        destination: &str,
    ) -> Result<Option<ConfirmedMoveCode>, String> {
        if source.mac_id == destination {
            return Ok(None);
        }
        let (destination_environment, confirmed_by) = if source.mac_id == self.local.mac_id {
            let Some(environment) = self.peer_environment(destination)? else {
                return Ok(None);
            };
            (environment, ConfirmedBy::Source)
        } else if destination == self.local.mac_id {
            (self.environment.clone(), ConfirmedBy::Destination)
        } else {
            return Ok(None);
        };
        if !crate::desktop::board_transport::active_mac(self.database, destination)
            .await
            .map_err(display)?
        {
            return Ok(None);
        }
        Ok(Some(ConfirmedMoveCode {
            scope: MoveCodeScope {
                operation_id: operation_id.to_string(),
                task_id: source.ticket.id.clone(),
                source_run_id: source.run_id.clone(),
                requester_person_id: self.local.person_id.clone(),
            },
            source_mac: source.mac_id.clone(),
            source_environment: source.environment.clone(),
            destination_mac: destination.to_owned(),
            destination_environment,
            confirmed_by,
        }))
    }

    async fn remote_command(
        &self,
        peer: &str,
        command: &BoardCommand,
    ) -> std::io::Result<BoardCommandOutcome> {
        dial_command(
            &self.host,
            &self.environment,
            &self.data_directory,
            &self.local.mac_id,
            peer,
        )
        .await?
        .request(command)
        .await
    }

    async fn check_source(&self, permit: ConfirmedMoveCode) -> Result<(), MoveCodeError> {
        if permit.source_mac == self.local.mac_id {
            return board_move_source::check_source(self.runtime(), &self.local.mac_id, &permit)
                .await;
        }
        let source = permit.source_mac.clone();
        match self
            .remote_command(&source, &BoardCommand::CheckMoveSource(permit))
            .await
        {
            Ok(BoardCommandOutcome::MoveSourceChecked(result)) => result,
            _ => Err(MoveCodeError::SourceTurnUnverified),
        }
    }
}

pub(super) async fn execute<R: Runtime>(
    webview: &Webview<R>,
    launch: &DesktopLaunchRuntime,
    operation_id: &str,
    run_id: &str,
    destination: &str,
) -> Result<MoveResult, String> {
    let operation =
        Uuid::parse_str(operation_id).map_err(|_| "This Move has an invalid request identity.")?;
    let Some(session) = MoveSession::read(webview, launch).await? else {
        return Ok(MoveResult::refused(
            "Move needs a linked My T3 Code environment.",
        ));
    };
    let Some(source) = session.source(run_id).await? else {
        return Ok(MoveResult::refused(
            "Ticketry could not verify the original chat.",
        ));
    };
    let Some(permit) = session.permit(operation, &source, destination).await? else {
        return Ok(MoveResult::refused(
            "The chosen Mac is not available for this chat.",
        ));
    };
    if permit.confirmed_by == ConfirmedBy::Source {
        return Ok(
            board_move_source::execute(session.runtime(), &session.local.mac_id, permit).await,
        );
    }
    MoveCodePermitStore::new(&session.data_directory)
        .record_local_move_here(&permit)
        .map_err(display)?;
    match session
        .remote_command(&source.mac_id, &BoardCommand::ExecuteBoardMove(permit))
        .await
    {
        Ok(BoardCommandOutcome::BoardMove(outcome)) => Ok(outcome),
        Ok(BoardCommandOutcome::Refused(_)) => Ok(MoveResult::refused(
            "The source Mac could not authorize this Move.",
        )),
        _ => Ok(MoveResult::Pending),
    }
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

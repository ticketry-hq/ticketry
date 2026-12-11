//! Domain commands over an established Board pair.

use std::{
    io,
    path::{Path, PathBuf},
};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use ticketry_agent_execution::{
    apply_local_board_workflow_request, receive_board_workflow_request, BoardLaunchAccepted,
    BoardLaunchDestination, BoardLaunchRefusal, BoardLaunchRequest, LocalProviderSignIn,
};
use ticketry_board_link::{BoardCommandConnection, EstablishedPair};
use ticketry_chat_host::AttachedHost;
use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    BoardLeaveReceipt, BoardWorkflowOutcome, BoardWorkflowRequest, BoardWorkflowSlot,
};
use tokio::io::{AsyncRead, AsyncWrite};

#[path = "board_move_code.rs"]
pub(super) mod move_code;

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", content = "request", rename_all = "snake_case")]
pub(super) enum BoardCommand {
    Workflow(BoardWorkflowRequest),
    RefreshIntroductions(super::board_introduction_refresh::IntroductionRequest),
    Launch(BoardLaunchRequest),
    ReturnNumbers(BoardLeaveReceipt),
    ObserveMoveCode(move_code::MoveCodeScope),
    ReceiveMoveCode(move_code::ReceiveMoveCode),
    PrepareMoveDestination(move_code::ConfirmedMoveCode),
    CheckMoveSource(move_code::ConfirmedMoveCode),
    FinishMoveDestination(super::board_move_destination::FinishMove),
    ReadMoveDestinationReceipt(super::board_move_destination::FinishMove),
    ExecuteBoardMove(move_code::ConfirmedMoveCode),
    ReadLinkView,
}

impl BoardCommand {
    fn needs_move_environment(&self) -> bool {
        matches!(
            self,
            Self::ObserveMoveCode(_)
                | Self::ReceiveMoveCode(_)
                | Self::PrepareMoveDestination(_)
                | Self::CheckMoveSource(_)
                | Self::FinishMoveDestination(_)
                | Self::ReadMoveDestinationReceipt(_)
                | Self::ExecuteBoardMove(_)
        )
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", content = "result", rename_all = "snake_case")]
pub(super) enum BoardCommandOutcome {
    Workflow(BoardWorkflowOutcome),
    Introductions(Vec<super::board_introductions::BoardIntroductionOffer>),
    Launch(Result<BoardLaunchAccepted, BoardLaunchRefusal>),
    ReturnedNumbers,
    MoveCodeObserved(
        Result<
            ticketry_workspace_runtime::MoveDestination,
            ticketry_workspace_runtime::MoveCodeError,
        >,
    ),
    MoveCodeReceived(Result<(), ticketry_workspace_runtime::MoveCodeError>),
    MoveDestinationPrepared(Result<(), ticketry_workspace_runtime::MoveCodeError>),
    MoveSourceChecked(Result<(), ticketry_workspace_runtime::MoveCodeError>),
    MoveDestinationFinished(
        Result<ticketry_runs::BoardChatMove, super::board_move_destination::FinishMoveFailure>,
    ),
    MoveDestinationReceipt(
        Result<
            Option<ticketry_runs::BoardChatMove>,
            super::board_move_destination::FinishMoveFailure,
        >,
    ),
    BoardMove(super::board_move_command::MoveResult),
    LinkView(super::board_peer_link_view::PeerLinkView),
    Refused(String),
}

pub(super) fn install_workflow(
    slot: &BoardWorkflowSlot,
    app: tauri::AppHandle,
    database: DatabaseConnection,
    chat: ticketry_launch::ChatHostSlot,
    data_directory: PathBuf,
) {
    slot.install(move |destination, request| {
        let app = app.clone();
        let database = database.clone();
        let chat = chat.clone();
        let data_directory = data_directory.clone();
        async move {
            let local = ticketry_settings::local_board_actor(&database)
                .await
                .map_err(|_| "workflow_destination_unavailable")?
                .ok_or("workflow_destination_unavailable")?;
            if ticketry_settings::has_departed(&database, &local.mac_id)
                .await
                .map_err(|_| "workflow_destination_unavailable")?
            {
                return Err("workflow_destination_unavailable");
            }
            if local.mac_id == destination {
                return apply_local_board_workflow_request(&database, &chat, &destination, request)
                    .await;
            }
            if ticketry_settings::has_departed(&database, &destination)
                .await
                .map_err(|_| "workflow_peer_unavailable")?
            {
                return Err("workflow_chat_not_owned");
            }
            let (host, environment) = super::board_readiness::selected_local_host(&app)
                .map_err(|_| "workflow_peer_unavailable")?;
            let connection = super::board_transport::dial_command(
                &host,
                &environment,
                &data_directory,
                &local.mac_id,
                &destination,
            )
            .await
            .map_err(|_| "workflow_peer_unavailable")?;
            match connection
                .request::<_, BoardCommandOutcome>(&BoardCommand::Workflow(request))
                .await
            {
                Ok(BoardCommandOutcome::Workflow(outcome)) => Ok(outcome),
                Ok(BoardCommandOutcome::Refused(code)) => match code.as_str() {
                    "workflow_chat_ended" => Err("workflow_chat_ended"),
                    "workflow_chat_not_owned" => Err("workflow_chat_not_owned"),
                    _ => Err("workflow_peer_refused"),
                },
                _ => Err("workflow_peer_unavailable"),
            }
        }
    });
}

#[derive(Clone, Copy)]
pub(super) struct BoardCommandRuntime<'a> {
    pub(super) database: &'a DatabaseConnection,
    pub(super) data_directory: &'a Path,
    pub(super) local_mac: &'a str,
    pub(super) terminal_launch: &'a TerminalLaunchService,
    pub(super) host: &'a AttachedHost,
    pub(super) environment: &'a str,
    pub(super) worktrees: Option<&'a ticketry_workspace_runtime::WorktreeOperations>,
}

pub(super) async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    connection: BoardCommandConnection<S>,
    runtime: BoardCommandRuntime<'_>,
) -> io::Result<()> {
    let BoardCommandRuntime {
        database,
        data_directory,
        local_mac,
        terminal_launch,
        host,
        environment,
        worktrees,
        ..
    } = runtime;
    connection
        .serve(async |peer: &str, command: BoardCommand| {
            if !super::board_transport::is_sharing(database, local_mac).await?
                || (!matches!(&command, BoardCommand::ReturnNumbers(_))
                    && !super::board_transport::active_mac(database, peer).await?)
            {
                return Ok(BoardCommandOutcome::Refused(
                    "board_command_membership_revoked".into(),
                ));
            }
            // ReturnNumbers has its own authenticated request receipt. Its
            // exact retry is valid after the receiver records the peer's
            // departure and loses the first reply.
            let permits = move_code::MoveCodePermitStore::new(data_directory);
            let source_environment = if command.needs_move_environment() {
                EstablishedPair::peer_environment(data_directory, local_mac, peer)?
            } else {
                None
            };
            let receiver = worktrees.zip(source_environment.as_deref()).map(
                |(worktrees, source_environment)| move_code::MoveCodeReceiver {
                    permits: &permits,
                    worktrees,
                    source_environment,
                    destination_environment: environment,
                },
            );
            Ok(match command {
                BoardCommand::ReadLinkView => {
                    match super::board_peer_link_view::answer(host, data_directory, local_mac, peer)
                        .await
                    {
                        Ok(view) => BoardCommandOutcome::LinkView(view),
                        Err(_) => BoardCommandOutcome::Refused("link_view_unavailable".into()),
                    }
                }
                BoardCommand::RefreshIntroductions(request) => BoardCommandOutcome::Introductions(
                    super::board_introduction_refresh::offer(
                        database,
                        data_directory,
                        local_mac,
                        environment,
                        peer,
                        request,
                    )
                    .await?,
                ),
                BoardCommand::Workflow(request) => {
                    match receive_board_workflow_request(
                        database,
                        terminal_launch.chat_host(),
                        peer,
                        request,
                    )
                    .await
                    {
                        Ok(receipt) => BoardCommandOutcome::Workflow(receipt),
                        Err(code) => BoardCommandOutcome::Refused(code.into()),
                    }
                }
                BoardCommand::Launch(request) => BoardCommandOutcome::Launch(
                    launch(database, terminal_launch, host, environment, peer, request).await,
                ),
                BoardCommand::ReturnNumbers(receipt) => {
                    if ticketry_work_management::accept_board_leave(database, peer, &receipt)
                        .await
                        .is_ok()
                    {
                        BoardCommandOutcome::ReturnedNumbers
                    } else {
                        BoardCommandOutcome::Refused("board_number_return_refused".into())
                    }
                }
                BoardCommand::ObserveMoveCode(scope) => {
                    move_code::observe(database, peer, scope, receiver).await
                }
                BoardCommand::ReceiveMoveCode(request) => {
                    move_code::receive(database, peer, request, receiver).await
                }
                BoardCommand::PrepareMoveDestination(permit) => {
                    let result = match source_environment.as_deref() {
                        Some(source) => {
                            super::board_move_destination::prepare(runtime, peer, source, &permit)
                                .await
                        }
                        None => Err(ticketry_workspace_runtime::MoveCodeError::InvalidRequest),
                    };
                    BoardCommandOutcome::MoveDestinationPrepared(result)
                }
                BoardCommand::CheckMoveSource(permit) => {
                    let result = if permit.confirmed_by == move_code::ConfirmedBy::Destination
                        && source_environment.as_deref()
                            == Some(permit.destination_environment.as_str())
                    {
                        super::board_move_source::check_source(runtime, peer, &permit).await
                    } else {
                        Err(ticketry_workspace_runtime::MoveCodeError::InvalidRequest)
                    };
                    BoardCommandOutcome::MoveSourceChecked(result)
                }
                BoardCommand::FinishMoveDestination(request) => {
                    let result = match source_environment.as_deref() {
                        Some(source) => {
                            super::board_move_destination::finish(runtime, peer, source, request)
                                .await
                        }
                        None => {
                            Err("The Move source environment does not match the Board link.".into())
                        }
                    };
                    BoardCommandOutcome::MoveDestinationFinished(result)
                }
                BoardCommand::ReadMoveDestinationReceipt(request) => {
                    let result = match source_environment.as_deref() {
                        Some(source) => {
                            super::board_move_destination::read_receipt(
                                runtime, peer, source, request,
                            )
                            .await
                        }
                        None => {
                            Err("The Move source environment does not match the Board link.".into())
                        }
                    };
                    BoardCommandOutcome::MoveDestinationReceipt(result)
                }
                BoardCommand::ExecuteBoardMove(permit) => {
                    let result = if permit.confirmed_by == move_code::ConfirmedBy::Destination
                        && source_environment.as_deref()
                            == Some(permit.destination_environment.as_str())
                    {
                        super::board_move_source::execute(runtime, peer, permit).await
                    } else {
                        super::board_move_command::MoveResult::refused(
                            "The Board link changed before Move.",
                        )
                    };
                    BoardCommandOutcome::BoardMove(result)
                }
            })
        })
        .await
}

async fn launch(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    host: &AttachedHost,
    environment: &str,
    peer: &str,
    request: BoardLaunchRequest,
) -> Result<BoardLaunchAccepted, BoardLaunchRefusal> {
    if request.host != Some(RunHostKind::T3Thread) {
        let mac_name = ticketry_settings::local_board_actor(database)
            .await
            .ok()
            .flatten()
            .map(|actor| actor.mac_name)
            .unwrap_or_else(|| "This Mac".into());
        return Err(BoardLaunchRefusal {
            mac_name,
            code: "remote_launch_chat_only".into(),
        });
    }
    let cleanup = TerminalCleanupService::with_tmux(database.clone());
    let sign_in = LocalBoardProvider(host);
    BoardLaunchDestination::new(database, terminal_launch, &cleanup, &sign_in)
        .with_local_chat_environment(environment)
        .receive(peer, request)
        .await
}

struct LocalBoardProvider<'a>(&'a AttachedHost);

#[async_trait::async_trait]
impl LocalProviderSignIn for LocalBoardProvider<'_> {
    async fn usable(&self, provider: &str, profile: Option<&str>) -> bool {
        profile.is_none()
            && self
                .0
                .local_provider_signed_in(provider)
                .await
                .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn a_board_code_request_requires_the_enrolled_move_environment() {
        let scope = move_code::MoveCodeScope {
            operation_id: "operation".into(),
            task_id: "ticket".into(),
            source_run_id: "run".into(),
            requester_person_id: "person".into(),
        };
        assert!(BoardCommand::ObserveMoveCode(scope).needs_move_environment());
    }

    #[test]
    fn board_launch_names_the_person_ticket_and_request_on_the_wire() {
        let command = BoardCommand::Launch(BoardLaunchRequest {
            request_id: "request".into(),
            work_item_id: "ticket".into(),
            person_id: "person".into(),
            host: Some(RunHostKind::T3Thread),
        });
        assert_eq!(
            to_value(command).unwrap(),
            json!({
                "operation": "launch",
                "request": { "requestId": "request", "workItemId": "ticket", "personId": "person", "host": "t3_thread" }
            })
        );
    }

    #[test]
    fn board_workflow_returns_a_distinct_continue_receipt() {
        let outcome = BoardCommandOutcome::Workflow(BoardWorkflowOutcome::Continued);
        assert_eq!(
            to_value(outcome).unwrap(),
            json!({ "kind": "workflow", "result": "continued" })
        );
    }
}

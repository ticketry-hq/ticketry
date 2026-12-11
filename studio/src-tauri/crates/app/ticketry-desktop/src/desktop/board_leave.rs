//! Keep the local board and offer certified unused numbers to one connected Mac.

use serde::Serialize;
use tauri::{Emitter, Manager, Runtime, State, Webview};

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(super) use connected::number_return_status;

use super::{
    board_readiness::BOARD_MEMBERSHIP_CHANGED, board_sharing_commands::require_owned_installation,
    launch_runtime::DesktopLaunchRuntime,
};

#[derive(Serialize)]
#[serde(tag = "numberReturn", rename_all = "kebab-case")]
pub(crate) enum BoardLeaveResult {
    NotConnected,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    Returned,
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    Unconfirmed,
}

#[tauri::command]
pub(crate) async fn desktop_leave_board<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    retry_number_return: Option<bool>,
) -> Result<BoardLeaveResult, String> {
    require_owned_installation(&webview)?;
    let app = webview.app_handle();
    let database = launch.commands()?;
    if retry_number_return == Some(true) {
        #[cfg(all(target_os = "macos", feature = "agent-chat"))]
        return connected::retry(app, database).await;
        #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
        return Ok(BoardLeaveResult::NotConnected);
    }
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    if let Some(result) = connected::leave(app, database).await? {
        return Ok(result);
    }
    ticketry_work_management::leave_board(database)
        .await
        .map_err(|error| error.to_string())?;
    let _ = app.emit(BOARD_MEMBERSHIP_CHANGED, ());
    Ok(BoardLeaveResult::NotConnected)
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod connected {
    use std::time::Duration;

    use sea_orm::{DatabaseConnection, EntityTrait, QueryOrder};
    use tauri::{AppHandle, Emitter, Manager, Runtime};
    use ticketry_entities::{BoardMacColumn, BoardMacEntity};

    use super::{BOARD_MEMBERSHIP_CHANGED, BoardLeaveResult};
    use crate::desktop::{
        board_commands::{BoardCommand, BoardCommandOutcome},
        board_readiness::selected_local_host,
        board_transport::dial_command,
        data_directory::DesktopDataDirectoryOwnership,
    };

    const COMMAND_TIMEOUT: Duration = Duration::from_secs(12);

    pub(in crate::desktop) async fn number_return_status(
        database: &DatabaseConnection,
        departed_mac: &str,
    ) -> Result<Option<&'static str>, sea_orm::DbErr> {
        Ok(ticketry_work_management::board_leave_delivery(
            database,
            &leave_operation_id(departed_mac),
        )
        .await?
        .map(|(_, acknowledged)| {
            if acknowledged {
                "returned"
            } else {
                "unconfirmed"
            }
        }))
    }

    pub(super) async fn retry<R: Runtime>(
        app: &AppHandle<R>,
        database: &DatabaseConnection,
    ) -> Result<BoardLeaveResult, String> {
        let Some(local) = ticketry_settings::local_board_actor(database)
            .await
            .map_err(display)?
        else {
            return Ok(BoardLeaveResult::NotConnected);
        };
        if !ticketry_settings::has_departed(database, &local.mac_id)
            .await
            .map_err(display)?
        {
            return Ok(BoardLeaveResult::NotConnected);
        }
        let operation_id = leave_operation_id(&local.mac_id);
        let Some((receipt, acknowledged)) =
            ticketry_work_management::board_leave_delivery(database, &operation_id)
                .await
                .map_err(display)?
        else {
            return Ok(BoardLeaveResult::NotConnected);
        };
        if acknowledged {
            return Ok(BoardLeaveResult::Returned);
        }
        let peer = receipt.recipient().to_owned();
        if ticketry_settings::has_departed(database, &peer)
            .await
            .map_err(display)?
        {
            return Ok(BoardLeaveResult::Unconfirmed);
        }
        let Ok((host, environment)) = selected_local_host(app) else {
            return Ok(BoardLeaveResult::Unconfirmed);
        };
        let directory = app.state::<DesktopDataDirectoryOwnership>();
        let dial = dial_command(
            &host,
            &environment,
            &directory.data_directory,
            &local.mac_id,
            &peer,
        );
        let Ok(Ok(connection)) = tokio::time::timeout(COMMAND_TIMEOUT, dial).await else {
            return Ok(BoardLeaveResult::Unconfirmed);
        };
        let command = BoardCommand::ReturnNumbers(receipt);
        let answer = tokio::time::timeout(COMMAND_TIMEOUT, connection.request(&command))
            .await
            .ok()
            .and_then(Result::ok);
        confirm(app, database, &operation_id, &peer, answer).await
    }

    pub(super) async fn leave<R: Runtime>(
        app: &AppHandle<R>,
        database: &DatabaseConnection,
    ) -> Result<Option<BoardLeaveResult>, String> {
        let Ok((host, environment)) = selected_local_host(app) else {
            return Ok(None);
        };
        let Some(local) = ticketry_settings::local_board_actor(database)
            .await
            .map_err(display)?
        else {
            return Ok(None);
        };
        let directory = app.state::<DesktopDataDirectoryOwnership>();
        let data_directory = &directory.data_directory;
        for peer in BoardMacEntity::find()
            .order_by_asc(BoardMacColumn::Id)
            .all(database)
            .await
            .map_err(display)?
        {
            if peer.id == local.mac_id
                || ticketry_settings::has_departed(database, &peer.id)
                    .await
                    .map_err(display)?
                || !ticketry_runs::board_peer_launch_status(database, &peer.id)
                    .await
                    .map_err(display)?
                    .is_some_and(|status| status.reachable)
            {
                continue;
            }
            let dial =
                || dial_command(&host, &environment, data_directory, &local.mac_id, &peer.id);
            let Ok(Ok(connection)) = tokio::time::timeout(COMMAND_TIMEOUT, dial()).await else {
                continue;
            };
            let operation_id = leave_operation_id(&local.mac_id);
            let receipt =
                ticketry_work_management::leave_board_for_peer(database, &operation_id, &peer.id)
                    .await
                    .map_err(display)?;
            let _ = app.emit(BOARD_MEMBERSHIP_CHANGED, ());
            let command = BoardCommand::ReturnNumbers(receipt);
            let answer = tokio::time::timeout(COMMAND_TIMEOUT, connection.request(&command)).await;
            let answer = match answer {
                Ok(Ok(answer)) => Some(answer),
                _ => match tokio::time::timeout(COMMAND_TIMEOUT, dial()).await {
                    Ok(Ok(retry)) => tokio::time::timeout(COMMAND_TIMEOUT, retry.request(&command))
                        .await
                        .ok()
                        .and_then(Result::ok),
                    _ => None,
                },
            };
            return confirm(app, database, &operation_id, &peer.id, answer)
                .await
                .map(Some);
        }
        Ok(None)
    }

    async fn confirm<R: Runtime>(
        app: &AppHandle<R>,
        database: &DatabaseConnection,
        operation_id: &str,
        peer: &str,
        answer: Option<BoardCommandOutcome>,
    ) -> Result<BoardLeaveResult, String> {
        if !matches!(answer, Some(BoardCommandOutcome::ReturnedNumbers)) {
            return Ok(BoardLeaveResult::Unconfirmed);
        }
        ticketry_work_management::acknowledge_board_leave(database, operation_id, peer)
            .await
            .map_err(display)?;
        let _ = app.emit(BOARD_MEMBERSHIP_CHANGED, ());
        Ok(BoardLeaveResult::Returned)
    }

    fn leave_operation_id(local_mac_id: &str) -> String {
        let name = format!("ticketry:board-leave:{local_mac_id}");
        uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, name.as_bytes()).to_string()
    }

    fn display(error: impl std::fmt::Display) -> String {
        error.to_string()
    }
}

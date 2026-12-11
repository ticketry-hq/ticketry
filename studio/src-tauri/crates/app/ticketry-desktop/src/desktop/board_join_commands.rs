//! Explicit Board preview and replacement commands from Ticketry Settings.

use serde::{Deserialize, Serialize};
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use tauri::{Emitter, Manager};
use tauri::{Runtime, State, Webview};
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use ticketry_settings::BoardPersonChoice;

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use super::{
    board_join_refusal::{join_failure, join_refusal},
    board_join_session::join_board_over_link,
    board_readiness::selected_local_host, board_sharing_commands::local_computer_name,
    board_transport::BoardTransport,
};
use super::{
    board_sharing_commands::require_owned_installation, launch_runtime::DesktopLaunchRuntime,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BoardJoinPreviewView {
    source_mac_id: String,
    people: Vec<BoardJoinPersonView>,
}

#[derive(Serialize)]
pub(crate) struct BoardJoinPersonView {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum BoardJoinPersonChoice {
    Existing { id: String },
    New { name: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BoardJoinReceiptView {
    backup_path: String,
}

#[tauri::command]
pub(crate) async fn desktop_board_join_preview<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    link_id: String,
) -> Result<BoardJoinPreviewView, String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    {
        let app = webview.app_handle();
        let state = app.state::<super::service_state::DesktopServiceState>();
        let _device_edit = state
            .chat_device_edit
            .try_lock()
            .map_err(|_| "Wait for the current Chat devices change, then try again.".to_owned())?;
        let database = launch.commands()?;
        if ticketry_settings::shares_active_board(database)
            .await
            .map_err(display)?
        {
            return Err("Leave this Mac’s current board before joining another one.".into());
        }
        let temporary_mac = uuid::Uuid::new_v4().to_string();
        let (transport, _) = join_transport(app).await?;
        let preview = transport
            .while_joining(transport.preview(&temporary_mac, &link_id))
            .await
            .map_err(join_refusal)?;
        Ok(BoardJoinPreviewView {
            source_mac_id: preview.source_mac_id,
            people: preview
                .people
                .into_iter()
                .map(|person| BoardJoinPersonView {
                    id: person.id,
                    name: person.name,
                })
                .collect(),
        })
    }
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (launch, link_id);
        Err("Board sharing is unavailable in this build.".into())
    }
}

#[tauri::command]
pub(crate) async fn desktop_board_join<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    link_id: String,
    source_mac_id: String,
    person: BoardJoinPersonChoice,
    accepts_remote_launches: Option<bool>,
) -> Result<BoardJoinReceiptView, String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    {
        let app = webview.app_handle();
        let state = app.state::<super::service_state::DesktopServiceState>();
        let _device_edit = state
            .chat_device_edit
            .try_lock()
            .map_err(|_| "Wait for the current Chat devices change, then try again.".to_owned())?;
        let database = launch.commands()?;
        let data_directory =
            ticketry_data_directory::established_data_directory().map_err(display)?;
        let person = match person {
            BoardJoinPersonChoice::Existing { id } => BoardPersonChoice::Existing(id),
            BoardJoinPersonChoice::New { name } => BoardPersonChoice::new_person(name),
        };
        let mac_name = local_computer_name().await?;
        let local_mac =
            ticketry_work_management::prepare_board_join_identity(database, &source_mac_id)
                .await
                .map_err(display)?;
        let (transport, environment) = join_transport(app).await?;
        let link = transport
            .while_joining(transport.enroll(&data_directory, &local_mac, &source_mac_id, &link_id))
            .await
            .map_err(join_refusal)?;
        let receipt = join_board_over_link(
            database,
            &data_directory,
            &local_mac,
            &environment,
            link,
            &mac_name,
            person,
            accepts_remote_launches,
        )
        .await
        .map_err(join_failure)?;
        let _ = webview
            .app_handle()
            .emit(super::board_readiness::BOARD_MEMBERSHIP_CHANGED, ());
        Ok(BoardJoinReceiptView {
            backup_path: receipt.backup.to_string_lossy().into_owned(),
        })
    }
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (
            launch,
            link_id,
            source_mac_id,
            person,
            accepts_remote_launches,
        );
        Err("Board sharing is unavailable in this build.".into())
    }
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
async fn join_transport<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<(BoardTransport, String), String> {
    let (host, environment) = selected_local_host(app)
        .map_err(|_| "Connect this Mac to its own T3 Code in Conversations → Chat devices.")?;
    let transport = BoardTransport::bind(host, environment.clone()).await.map_err(display)?;
    Ok((transport, environment))
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

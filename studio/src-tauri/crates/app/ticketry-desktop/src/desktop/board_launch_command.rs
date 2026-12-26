//! The main Studio view can request a chat on an enrolled Board Mac.

use serde::Serialize;
use tauri::{Runtime, State, Webview};
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use ticketry_agent_execution::{BoardLaunchAccepted, BoardLaunchRefusal, BoardLaunchRequest};
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use ticketry_runs::RunHostKind;
use ticketry_settings::LaunchChoice;

use super::{
    board_sharing_commands::require_owned_installation, launch_runtime::DesktopLaunchRuntime,
};

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum BoardLaunchAnswer {
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    Launched {
        run_id: String,
        host: RunHostKind,
    },
    Refused {
        code: String,
        mac_name: String,
    },
}

/// Why a launch another Mac was asked for did not return a run.
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(super) enum SendFailure {
    /// The named Mac was never asked.
    Unreachable(String),
    /// The named Mac was asked and its answer was lost.
    Unconfirmed(String),
    Refused(BoardLaunchRefusal),
}

/// Asks an enrolled Board Mac to start a run, as this Mac's person.
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(super) async fn send_launch<R: Runtime>(
    app: &tauri::AppHandle<R>,
    database: &sea_orm::DatabaseConnection,
    data_directory: &std::path::Path,
    board_mac_id: &str,
    request: impl FnOnce(String) -> BoardLaunchRequest,
) -> Result<BoardLaunchAccepted, SendFailure> {
    use super::board_commands::{BoardCommand, BoardCommandOutcome};

    let destination = ticketry_settings::board_actor_for_mac(database, board_mac_id)
        .await
        .ok()
        .flatten();
    let name = destination.as_ref().map_or_else(
        || "the other Mac".to_owned(),
        |actor| actor.mac_name.clone(),
    );
    let unreachable = || SendFailure::Unreachable(name.clone());
    let local = ticketry_settings::local_board_actor(database)
        .await
        .ok()
        .flatten()
        .filter(|local| local.mac_id != board_mac_id)
        .ok_or_else(unreachable)?;
    if destination.is_none()
        || ticketry_settings::has_departed(database, &local.mac_id)
            .await
            .unwrap_or(true)
        || ticketry_settings::has_departed(database, board_mac_id)
            .await
            .unwrap_or(true)
    {
        return Err(unreachable());
    }
    let (host, environment) =
        super::board_readiness::selected_local_host(app).map_err(|_| unreachable())?;
    let connection = super::board_transport::dial_command(
        &host,
        &environment,
        data_directory,
        &local.mac_id,
        board_mac_id,
    )
    .await
    .map_err(|_| unreachable())?;
    let command = BoardCommand::Launch(request(local.person_id));
    match connection.request::<_, BoardCommandOutcome>(&command).await {
        Ok(BoardCommandOutcome::Launch(Ok(accepted))) => Ok(accepted),
        Ok(BoardCommandOutcome::Launch(Err(refusal))) => Err(SendFailure::Refused(refusal)),
        _ => Err(SendFailure::Unconfirmed(name)),
    }
}

#[tauri::command]
pub(crate) async fn desktop_launch_on_board_mac<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    board_mac_id: String,
    issue_id: String,
    request_id: String,
    choice: Option<LaunchChoice>,
    note: Option<String>,
    just_chat: Option<bool>,
) -> Result<BoardLaunchAnswer, String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    {
        use tauri::Manager;

        let data_directory = ticketry_data_directory::established_data_directory()
            .map_err(|error| error.to_string())?;
        let sent = send_launch(
            webview.app_handle(),
            launch.commands()?,
            &data_directory,
            &board_mac_id,
            |person_id| BoardLaunchRequest {
                request_id,
                work_item_id: issue_id,
                person_id,
                host: Some(RunHostKind::T3Thread),
                choice,
                note,
                just_chat: just_chat.unwrap_or(false),
                state_id: None,
            },
        )
        .await;
        match sent {
            Ok(accepted) => Ok(BoardLaunchAnswer::Launched {
                run_id: accepted.run_id,
                host: accepted.host,
            }),
            Err(SendFailure::Refused(refusal)) => Ok(BoardLaunchAnswer::Refused {
                code: refusal.code,
                mac_name: refusal.mac_name,
            }),
            Err(SendFailure::Unreachable(mac_name)) => Ok(BoardLaunchAnswer::Refused {
                code: "remote_launch_peer_unavailable".into(),
                mac_name,
            }),
            Err(SendFailure::Unconfirmed(name)) => {
                Err(format!("Couldn’t confirm the launch on {name}."))
            }
        }
    }
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (
            launch,
            board_mac_id,
            issue_id,
            request_id,
            choice,
            note,
            just_chat,
        );
        Ok(BoardLaunchAnswer::Refused {
            code: "remote_launch_peer_unavailable".into(),
            mac_name: "the other Mac".into(),
        })
    }
}

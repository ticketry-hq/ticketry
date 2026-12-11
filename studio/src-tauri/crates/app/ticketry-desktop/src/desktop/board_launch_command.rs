//! The main Studio view can request a chat on an enrolled Board Mac.

use serde::Serialize;
use tauri::{Runtime, State, Webview};
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
use ticketry_runs::RunHostKind;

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

#[tauri::command]
pub(crate) async fn desktop_launch_on_board_mac<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    board_mac_id: String,
    issue_id: String,
    request_id: String,
) -> Result<BoardLaunchAnswer, String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    {
        use super::{
            board_commands::{BoardCommand, BoardCommandOutcome},
            board_readiness::selected_local_host,
            board_transport::dial_command,
        };
        use tauri::Manager;
        use ticketry_agent_execution::BoardLaunchRequest;

        let database = launch.commands()?;
        let owner = ticketry_settings::local_board_actor(database)
            .await
            .map_err(|error| error.to_string())?;
        let destination = ticketry_settings::board_actor_for_mac(database, &board_mac_id)
            .await
            .map_err(|error| error.to_string())?;
        let name = destination
            .as_ref()
            .map(|actor| actor.mac_name.as_str())
            .unwrap_or("the other Mac");
        let refuse = |code: &str| BoardLaunchAnswer::Refused {
            code: code.to_owned(),
            mac_name: name.to_owned(),
        };
        let Some(local) = owner.filter(|local| local.mac_id != board_mac_id) else {
            return Ok(refuse("remote_launch_peer_unavailable"));
        };
        if destination.is_none()
            || ticketry_settings::has_departed(database, &local.mac_id)
                .await
                .unwrap_or(true)
            || ticketry_settings::has_departed(database, &board_mac_id)
                .await
                .unwrap_or(true)
        {
            return Ok(refuse("remote_launch_peer_unavailable"));
        }
        let Ok((host, environment)) = selected_local_host(webview.app_handle()) else {
            return Ok(refuse("remote_launch_peer_unavailable"));
        };
        let data_directory = ticketry_data_directory::established_data_directory()
            .map_err(|error| error.to_string())?;
        let Ok(connection) = dial_command(
            &host,
            &environment,
            &data_directory,
            &local.mac_id,
            &board_mac_id,
        )
        .await
        else {
            return Ok(refuse("remote_launch_peer_unavailable"));
        };
        let request = BoardCommand::Launch(BoardLaunchRequest {
            request_id,
            work_item_id: issue_id,
            person_id: local.person_id,
            host: Some(RunHostKind::T3Thread),
        });
        Ok(
            match connection.request::<_, BoardCommandOutcome>(&request).await {
                Ok(BoardCommandOutcome::Launch(Ok(accepted))) => BoardLaunchAnswer::Launched {
                    run_id: accepted.run_id,
                    host: accepted.host,
                },
                Ok(BoardCommandOutcome::Launch(Err(error))) => BoardLaunchAnswer::Refused {
                    code: error.code,
                    mac_name: error.mac_name,
                },
                _ => return Err(format!("Couldn’t confirm the launch on {name}.")),
            },
        )
    }
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (launch, board_mac_id, issue_id, request_id);
        Ok(BoardLaunchAnswer::Refused {
            code: "remote_launch_peer_unavailable".into(),
            mac_name: "the other Mac".into(),
        })
    }
}

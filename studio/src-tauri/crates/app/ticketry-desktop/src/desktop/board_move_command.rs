//! Main-window entry points for a confirmed Move and its available destinations.

use serde::{Deserialize, Serialize};
use tauri::{Runtime, State, Webview};

use super::{
    board_sharing_commands::require_owned_installation, launch_runtime::DesktopLaunchRuntime,
};

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
#[path = "board_move_command_native.rs"]
mod native;

#[derive(Deserialize, Serialize)]
#[cfg_attr(test, derive(Debug))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum MoveResult {
    Moved {
        destination_run_id: String,
        destination_mac_id: String,
        source_retired: bool,
    },
    Pending,
    CheckoutBlocked {
        reason: String,
    },
    Refused {
        reason: String,
        code_copied: bool,
        retry_same_operation: bool,
    },
    Conflict {
        source_mac_name: String,
        destination_mac_name: String,
    },
}

impl MoveResult {
    pub(super) fn refused(reason: impl Into<String>) -> Self {
        Self::Refused {
            reason: reason.into(),
            code_copied: false,
            retry_same_operation: true,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MoveTarget {
    mac_id: String,
    name: String,
    here: bool,
    availability: MoveAvailability,
}

#[cfg_attr(
    not(all(target_os = "macos", feature = "agent-chat")),
    allow(dead_code)
)]
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum MoveAvailability {
    Ready,
    Unavailable { reason: String },
    NeedsFolder { repository: MoveRepository },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MoveRepository {
    source_mac_id: String,
    repository_address: String,
}

#[tauri::command]
pub(crate) async fn desktop_board_chat_move_targets<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    run_id: String,
) -> Result<Vec<MoveTarget>, String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    return native::targets(&webview, &launch, &run_id).await;
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (launch, run_id);
        Ok(Vec::new())
    }
}

#[tauri::command]
pub(crate) async fn desktop_move_board_chat<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    operation_id: String,
    run_id: String,
    destination_mac_id: String,
) -> Result<MoveResult, String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    return native::execute(
        &webview,
        &launch,
        &operation_id,
        &run_id,
        &destination_mac_id,
    )
    .await;
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (launch, operation_id, run_id, destination_mac_id);
        Ok(MoveResult::refused(
            "Move needs a linked My T3 Code environment.",
        ))
    }
}

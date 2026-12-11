//! Main-webview commands for explicit local T3 worktree adoption.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{Runtime, State, Webview};
use ticketry_workspace_runtime::{T3WorktreePreview, WorktreeOperations, WorktreeStatusView};

use crate::desktop::{launch_runtime::DesktopLaunchRuntime, main_webview::require_main_webview};

const MAIN_ONLY: &str = "T3 worktree actions are restricted to Ticketry’s main web view.";

#[cfg(test)]
#[path = "t3_worktree_command_tests.rs"]
mod command_tests;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct T3WorktreeAdoptionPreview {
    chat_title: String,
    #[serde(flatten)]
    worktree: T3WorktreePreview,
}

#[tauri::command]
pub(crate) async fn desktop_preview_t3_worktree_adoption<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    task_id: String,
    chat: String,
) -> Result<T3WorktreeAdoptionPreview, String> {
    require_main_webview(&webview, MAIN_ONLY)?;
    let worktrees = worktrees(&launch)?;
    let (chat_title, checkout) = resolve_chat(&webview, &chat).await?;
    let worktree = worktrees
        .preview_t3_adoption(&task_id, &checkout)
        .await
        .map_err(|error| error.to_string())?;
    Ok(T3WorktreeAdoptionPreview {
        chat_title,
        worktree,
    })
}

#[tauri::command]
pub(crate) async fn desktop_adopt_t3_worktree<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    task_id: String,
    chat: String,
    expected_checkout_path: String,
    expected_branch: String,
    expected_head: String,
    operation_id: String,
) -> Result<WorktreeStatusView, String> {
    require_main_webview(&webview, MAIN_ONLY)?;
    let worktrees = worktrees(&launch)?;
    let (_, checkout) = resolve_chat(&webview, &chat).await?;
    let expected = T3WorktreePreview {
        checkout_path: expected_checkout_path,
        branch: expected_branch,
        head: expected_head,
    };
    worktrees
        .adopt_t3_worktree(&task_id, &checkout, &expected, &operation_id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn desktop_unlink_t3_worktree<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    task_id: String,
    operation_id: String,
) -> Result<WorktreeStatusView, String> {
    require_main_webview(&webview, MAIN_ONLY)?;
    worktrees(&launch)?
        .unlink_t3_worktree(&task_id, &operation_id)
        .await
        .map_err(|error| error.to_string())
}

fn worktrees(launch: &DesktopLaunchRuntime) -> Result<&WorktreeOperations, String> {
    launch
        .composed_runtime()?
        .worktree_operations()
        .ok_or_else(|| "Worktree operations are unavailable.".into())
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
async fn resolve_chat<R: Runtime>(
    webview: &Webview<R>,
    chat: &str,
) -> Result<(String, PathBuf), String> {
    use tauri::Manager;

    let scene = crate::desktop::chat_server_choice::server_scene(webview.app_handle())
        .ok_or("The local My T3 Code connection is unavailable.")?;
    let chat = ticketry_chat_host::resolve_local_worktree_chat(
        scene.attached.values().map(AsRef::as_ref),
        chat,
    )
    .await?;
    Ok((chat.title, chat.checkout_path))
}

#[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
async fn resolve_chat<R: Runtime>(
    _webview: &Webview<R>,
    _chat: &str,
) -> Result<(String, PathBuf), String> {
    Err("Local My T3 Code is unavailable in this build.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preview_json_contains_the_chat_title_and_exact_confirmation_fields() {
        let preview = T3WorktreeAdoptionPreview {
            chat_title: "Chat title".into(),
            worktree: T3WorktreePreview {
                checkout_path: "/fixture/checkout".into(),
                branch: "ticket".into(),
                head: "fixture-head".into(),
            },
        };
        assert_eq!(
            serde_json::to_value(preview).unwrap(),
            json!({
                "chatTitle": "Chat title",
                "checkoutPath": "/fixture/checkout",
                "branch": "ticket",
                "head": "fixture-head"
            })
        );
    }
}

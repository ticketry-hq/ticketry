use serde_json::json;

use crate::desktop::{
    child_webview_harness::{app_with_chat_child, invoke},
    launch_runtime::DesktopLaunchRuntime,
};

#[test]
fn t3_worktree_commands_are_registered_with_camel_case_arguments_and_a_main_view_gate() {
    let views = app_with_chat_child(
        |builder| builder.manage(DesktopLaunchRuntime::new()),
        tauri::generate_handler![
            super::desktop_preview_t3_worktree_adoption,
            super::desktop_adopt_t3_worktree,
            super::desktop_unlink_t3_worktree,
        ],
    );
    let commands = [
        (
            "desktop_preview_t3_worktree_adoption",
            json!({ "taskId": "task", "chat": "t3-thread://v2/local/thread" }),
        ),
        (
            "desktop_adopt_t3_worktree",
            json!({
                "taskId": "task",
                "chat": "t3-thread://v2/local/thread",
                "expectedCheckoutPath": "/fixture/checkout",
                "expectedBranch": "ticket",
                "expectedHead": "fixture-head",
                "operationId": "adopt"
            }),
        ),
        (
            "desktop_unlink_t3_worktree",
            json!({ "taskId": "task", "operationId": "unlink" }),
        ),
    ];
    for (command, args) in commands {
        let main_error = invoke(&views.main, command, args.clone()).unwrap_err();
        assert!(
            main_error.contains("startup handoff"),
            "{command}: {main_error}"
        );
        let child_error = invoke(&views.chat, command, args).unwrap_err();
        assert!(
            child_error.contains("restricted"),
            "{command}: {child_error}"
        );
    }
}

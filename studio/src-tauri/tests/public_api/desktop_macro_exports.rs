//! Reviewed, compiler-visible Tauri macro leaves on the actual desktop facade.
#![allow(unused_imports)]

use ticketry_desktop::{
    __cmd__desktop_adopt_t3_worktree, __cmd__desktop_preview_t3_worktree_adoption,
    __cmd__desktop_unlink_t3_worktree, __tauri_command_name_desktop_adopt_t3_worktree,
    __tauri_command_name_desktop_preview_t3_worktree_adoption,
    __tauri_command_name_desktop_unlink_t3_worktree,
    __cmd__desktop_leave_board,
    __tauri_command_name_desktop_leave_board,
    __cmd__desktop_activate_board_sharing,
    __tauri_command_name_desktop_activate_board_sharing,
    __cmd__desktop_append_frontend_log, __cmd__desktop_apply_global_mcp_setup,
    __cmd__desktop_approve_executable_path, __cmd__desktop_file_logging_enabled,
    __cmd__desktop_board_join, __cmd__desktop_board_join_preview,
    __cmd__desktop_launch_on_board_mac,
    __cmd__desktop_board_sharing_status,
    __cmd__desktop_check_global_mcp_connections,
    __cmd__desktop_latest_crash_collection_outcome, __cmd__desktop_launch_default_coding_agent,
    __cmd__desktop_launch_options, __cmd__desktop_waiting_launch,
    __tauri_command_name_desktop_launch_options, __tauri_command_name_desktop_waiting_launch,
    __cmd__desktop_pick_folder, __cmd__desktop_preflight_report,
    __cmd__desktop_prepare_board_module_folder,
    __cmd__desktop_prepare_directory_trust, __cmd__desktop_retry_services,
    __cmd__desktop_reveal_crash_report_folder, __cmd__desktop_runtime_configuration,
    __cmd__desktop_toggle_handy_transcription, __cmd__desktop_update_check,
    __cmd__desktop_update_download_and_install, __cmd__desktop_update_restart,
    __cmd__desktop_validate_module_folder, __cmd__native_terminal_attach,
    __cmd__native_terminal_available, __cmd__native_terminal_detach, __cmd__native_terminal_focus,
    __cmd__native_terminal_hide, __cmd__native_terminal_reconcile_frame,
    __cmd__native_terminal_set_frame, __cmd__native_terminal_set_module_manager_shortcut,
    __cmd__native_terminal_set_webview_interaction, __cmd__native_terminal_show,
    __cmd__native_terminal_trace, __cmd__viewer_attach, __cmd__viewer_detach, __cmd__viewer_input,
    __cmd__viewer_resize, __cmd__viewer_scroll, __cmd__viewer_status,
    __tauri_command_name_desktop_append_frontend_log,
    __tauri_command_name_desktop_apply_global_mcp_setup,
    __tauri_command_name_desktop_approve_executable_path,
    __tauri_command_name_desktop_board_join, __tauri_command_name_desktop_board_join_preview,
    __tauri_command_name_desktop_launch_on_board_mac,
    __tauri_command_name_desktop_board_sharing_status,
    __tauri_command_name_desktop_check_global_mcp_connections,
    __tauri_command_name_desktop_file_logging_enabled,
    __tauri_command_name_desktop_latest_crash_collection_outcome,
    __tauri_command_name_desktop_launch_default_coding_agent,
    __tauri_command_name_desktop_pick_folder, __tauri_command_name_desktop_preflight_report,
    __tauri_command_name_desktop_prepare_board_module_folder,
    __tauri_command_name_desktop_prepare_directory_trust,
    __tauri_command_name_desktop_retry_services,
    __tauri_command_name_desktop_reveal_crash_report_folder,
    __tauri_command_name_desktop_runtime_configuration,
    __tauri_command_name_desktop_toggle_handy_transcription,
    __tauri_command_name_desktop_update_check,
    __tauri_command_name_desktop_update_download_and_install,
    __tauri_command_name_desktop_update_restart,
    __tauri_command_name_desktop_validate_module_folder,
    __tauri_command_name_native_terminal_attach, __tauri_command_name_native_terminal_available,
    __tauri_command_name_native_terminal_detach, __tauri_command_name_native_terminal_focus,
    __tauri_command_name_native_terminal_hide,
    __tauri_command_name_native_terminal_reconcile_frame,
    __tauri_command_name_native_terminal_set_frame,
    __tauri_command_name_native_terminal_set_module_manager_shortcut,
    __tauri_command_name_native_terminal_set_webview_interaction,
    __tauri_command_name_native_terminal_show, __tauri_command_name_native_terminal_trace,
    __tauri_command_name_viewer_attach, __tauri_command_name_viewer_detach,
    __tauri_command_name_viewer_input, __tauri_command_name_viewer_resize,
    __tauri_command_name_viewer_scroll, __tauri_command_name_viewer_status,
};

// Chat tab commands: the real ones with `agent-chat` on macOS, the
// unavailable stub otherwise. Both builds export the same leaves.
use ticketry_desktop::{
    __cmd__agent_chat_close, __cmd__agent_chat_deselect, __cmd__agent_chat_endpoint,
    __cmd__agent_chat_focus, __cmd__agent_chat_host_restart, __cmd__agent_chat_place,
    __cmd__agent_chat_open_remote_in_t3, __cmd__agent_chat_select, __cmd__agent_chat_set_overlay,
    __tauri_command_name_agent_chat_close, __tauri_command_name_agent_chat_deselect,
    __tauri_command_name_agent_chat_endpoint, __tauri_command_name_agent_chat_focus,
    __tauri_command_name_agent_chat_host_restart, __tauri_command_name_agent_chat_place,
    __tauri_command_name_agent_chat_open_remote_in_t3, __tauri_command_name_agent_chat_select, __tauri_command_name_agent_chat_set_overlay,
};

// Settings > Phone commands: real with `agent-chat` on macOS, the
// unavailable stub otherwise.
use ticketry_desktop::{
    __cmd__phone_access_read, __cmd__phone_access_save_route, __cmd__phone_device_revoke,
    __cmd__phone_pairing_check, __cmd__phone_pairing_create, __cmd__phone_pairing_withdraw,
    __tauri_command_name_phone_access_read, __tauri_command_name_phone_access_save_route,
    __tauri_command_name_phone_device_revoke, __tauri_command_name_phone_pairing_check,
    __tauri_command_name_phone_pairing_create, __tauri_command_name_phone_pairing_withdraw,
};

// Settings > Phone app commands: the same in every build.
use ticketry_desktop::{
    __cmd__phone_link_create_code, __cmd__phone_link_remove_device, __cmd__phone_link_set_enabled,
    __cmd__phone_link_status, __tauri_command_name_phone_link_create_code,
    __tauri_command_name_phone_link_remove_device, __tauri_command_name_phone_link_set_enabled,
    __tauri_command_name_phone_link_status,
};

// Chat host install commands: real with `agent-chat` on macOS, the
// unavailable stub otherwise.
use ticketry_desktop::{
    __cmd__agent_chat_host_install, __cmd__agent_chat_host_install_cancel,
    __cmd__agent_chat_host_install_from_file, __cmd__agent_chat_host_install_status,
    __cmd__agent_chat_host_reinstall, __tauri_command_name_agent_chat_host_install,
    __tauri_command_name_agent_chat_host_install_cancel,
    __tauri_command_name_agent_chat_host_install_from_file,
    __tauri_command_name_agent_chat_host_install_status,
    __tauri_command_name_agent_chat_host_reinstall,
};

// Chat-server commands (Phase 6 S6): real with `agent-chat` on macOS, the
// unavailable stub otherwise.
use ticketry_desktop::{
    __cmd__agent_chat_server_connect, __cmd__agent_chat_server_disconnect,
    __cmd__agent_chat_server_read, __cmd__agent_chat_server_set_mode,
    __tauri_command_name_agent_chat_server_connect,
    __tauri_command_name_agent_chat_server_disconnect,
    __tauri_command_name_agent_chat_server_read,
    __tauri_command_name_agent_chat_server_set_mode,
};

#[cfg(feature = "desktop-acceptance")]
use ticketry_desktop::{
    __cmd__native_terminal_retention_benchmark,
    __tauri_command_name_native_terminal_retention_benchmark,
};

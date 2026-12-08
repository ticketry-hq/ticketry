//! The Tauri desktop shell: process ownership and in-process Rust services,
//! and the small contract Studio's webview is allowed to see.
//!
//! Nothing here knows about work-item domain logic. It owns the data
//! directory, starts process-local tasks, and publishes
//! service health plus user notices to the frontend.

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod archive_file_selection;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod attached_chat_host;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod t3_code_search_ports;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod chat_host_install_runtime;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod chat_host_runtime;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod chat_host_startup;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod chat_launch_runtime;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) mod chat_server_choice;
#[cfg(test)]
pub(crate) mod child_webview_harness;
pub(crate) mod commands;
pub(crate) mod crash_reports;
pub(crate) mod data_directory;
pub(crate) mod document_protocol;
pub(crate) mod edition_peripherals;
pub(crate) mod environment;
pub(crate) mod folder_selection;
pub(crate) mod frontend_log;
pub(crate) mod global_mcp_registration;
pub(crate) mod handy;
pub(crate) mod launch_runtime;
pub(crate) mod lifecycle;
pub(crate) mod main_webview;
pub(crate) mod mcp_runtime;
#[cfg(target_os = "macos")]
pub(crate) mod microphone_permission;
pub(crate) mod packaged_binaries;
pub(crate) mod planner_runtime;
pub(crate) mod readiness_publication;
pub(crate) mod run;
pub(crate) mod runs_handoff;
pub(crate) mod runtime_configuration;
pub(crate) mod rust_runtime_launch;
pub(crate) mod service_health;
pub(crate) mod service_state;
pub(crate) mod startup;
pub(crate) mod startup_trace;
pub(crate) mod user_notices;
pub(crate) mod window_menu;
pub(crate) mod workspace_handoff;

pub use run::run;

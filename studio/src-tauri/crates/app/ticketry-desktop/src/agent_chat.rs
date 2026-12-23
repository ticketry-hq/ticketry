//! Chat tabs: T3's thread page in a child web view of the main window.
//!
//! Phase 1 of the T3 chat host plan. The real implementation compiles only on
//! macOS with the `agent-chat` feature. Release builds include it unless built
//! with `TICKETRY_AGENT_CHAT=0`; development and acceptance builds need
//! `TICKETRY_AGENT_CHAT=1`. Every other build registers the same commands as
//! an unavailable stub, so the invoke surface and the capability stay identical.

#[cfg(all(
    target_os = "macos",
    feature = "agent-chat",
    feature = "desktop-acceptance"
))]
mod acceptance_driver;
#[cfg(all(
    target_os = "macos",
    feature = "agent-chat",
    feature = "desktop-acceptance"
))]
mod acceptance_probe;
#[cfg(all(
    target_os = "macos",
    feature = "agent-chat",
    feature = "desktop-acceptance"
))]
mod acceptance_reading_position;
#[cfg(all(
    target_os = "macos",
    feature = "agent-chat",
    feature = "desktop-acceptance"
))]
mod acceptance_scenarios;
#[cfg(all(
    target_os = "macos",
    feature = "agent-chat",
    feature = "desktop-acceptance"
))]
mod acceptance_unused_view;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod channel_payloads;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod commands;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod control;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod install_commands;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod key_monitor;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod phone_commands;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod phone_connect_cache;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod phone_pairing_slot;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod phone_payloads;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod remote_chat_unavailable;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod remote_version_recovery;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod route_guard;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod select_view;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod server_commands;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod state;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod store;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod unused_view_sweep;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod view_builder;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod view_ending;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod view_placement;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
mod views;

#[cfg(all(
    target_os = "macos",
    feature = "agent-chat",
    feature = "desktop-acceptance"
))]
pub(crate) use acceptance_driver::run_agent_chat_acceptance_if_requested;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use channel_payloads::deliver_to_owner as deliver_channel_payload;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use commands::*;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use control::{
    close_environment_views, reset_for_page_load as reset_agent_chat_for_page_load,
};
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use install_commands::*;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use key_monitor::data_store_supported;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use phone_commands::*;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use phone_connect_cache::PhoneConnectCache;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use phone_pairing_slot::PhonePairingSlot;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use server_commands::*;
#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(crate) use state::AgentChatState;

#[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
mod unavailable;
#[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
pub(crate) use unavailable::*;

#[cfg(test)]
#[path = "agent_chat/commands_tests.rs"]
mod tests;

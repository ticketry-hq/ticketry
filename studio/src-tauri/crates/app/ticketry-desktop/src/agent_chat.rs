//! Chat tabs: T3's thread page in a child web view of the main window.
//!
//! Phase 1 of the T3 chat host plan. The real implementation compiles only on
//! macOS with the `agent-chat-dev` feature, which `TICKETRY_AGENT_CHAT=1` turns
//! on for development and acceptance builds. Every other build registers the
//! same commands as an unavailable stub, so the invoke surface and the
//! capability stay identical and no chat code ships by default.

#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
mod commands;
#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
mod key_monitor;
#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
mod route_guard;
#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
mod state;
#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
mod view_builder;
#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
mod views;

#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
pub(crate) use commands::*;
#[cfg(all(target_os = "macos", feature = "agent-chat-dev"))]
pub(crate) use state::AgentChatState;

#[cfg(not(all(target_os = "macos", feature = "agent-chat-dev")))]
mod unavailable;
#[cfg(not(all(target_os = "macos", feature = "agent-chat-dev")))]
pub(crate) use unavailable::*;

#[cfg(test)]
#[path = "agent_chat/commands_tests.rs"]
mod tests;

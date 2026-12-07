#![deny(private_bounds, private_interfaces)]

//! What Ticketry knows about a T3 Code chat host, and the sidecar it runs.
//!
//! The crate supervises one pinned `t3` sidecar per data directory
//! ([`ChatHostSupervisor`]): it adopts a live server left by an earlier session
//! or spawns one with a built environment, checks the running release against
//! [`T3_PIN`], issues a bearer session through the pinned CLI, speaks T3's
//! orchestration protocol over one WebSocket, and publishes the host's own
//! [`ChatHostStatus`]. Chat views reach either the supervised host or, when no
//! supervised host is configured, the Phase 1 development file, through one
//! [`ChatEndpoint`]. It also decides what a chat tab shows from one
//! route-guard sample.
//!
//! Nothing here ever logs or returns a bearer token, a WebSocket ticket or a
//! pairing credential except [`PairingToken::expose_for_url_fragment`], whose
//! caller puts it straight into a navigation. The bearer type is never
//! exported.

mod auth_session;
mod chat_endpoint;
mod dev_endpoint;
mod host_bring_up;
mod host_config;
mod host_health;
mod host_status;
mod orchestration_commands;
mod pairing;
mod pin;
mod route_verdict;
mod rpc_connection;
mod rpc_envelope;
mod runtime_record;
mod secret;
mod settings_patch;
mod sidecar_process;
mod supervisor;
mod thread_snapshot;
mod ws_ticket;

#[cfg(test)]
mod test_support;

pub use chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
pub use dev_endpoint::{DevEndpoint, DevEndpointError, PublicChatEndpoint, DEV_ENDPOINT_VARIABLE};
pub use host_config::{
    ChatHostConfig, ChatHostConfigError, T3_DEFAULT_PORT, T3_EXECUTABLE_VARIABLE, T3_PORT_VARIABLE,
};
pub use host_status::{ChatHostStatus, ChatHostStatusReason};
pub use pairing::{mint_pairing_token, PairingError, PairingToken};
pub use pin::{T3Pin, T3_PIN};
pub use route_verdict::{route_verdict, RouteReport, RouteVerdict};
pub use supervisor::ChatHostSupervisor;
pub use thread_snapshot::{fetch_thread_standing, ThreadStanding};

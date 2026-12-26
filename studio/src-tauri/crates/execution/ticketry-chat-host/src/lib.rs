#![deny(private_bounds, private_interfaces)]

//! What Ticketry knows about a T3 Code chat host, and the sidecar it runs.
//!
//! The crate supervises one pinned `t3` sidecar per data directory
//! ([`ChatHostSupervisor`]): it adopts a live server left by an earlier session
//! or spawns one with a built environment, checks the running release against
//! [`T3_PIN`], issues a bearer session through the pinned CLI, speaks T3's
//! orchestration protocol over one WebSocket, and publishes the host's own
//! [`ChatHostStatus`]. The pinned release is read from `config/t3-pin.json`
//! ([`t3_release_pin`]); [`ChatHostInstaller`] downloads it on a person's
//! click (or installs it from a chosen file), verifies it against the pin's
//! sha256 and tree digest, and installs it read-only under the data
//! directory, which every launch re-verifies. [`ChatHostExecutable`] decides
//! once per launch whether the override, the installed release or the
//! development file runs. Chat views reach either the supervised host or, when no
//! supervised host is configured, the Phase 1 development file, through one
//! [`ChatEndpoint`]. It also decides what a chat tab shows from one
//! route-guard sample.
//!
//! A sidecar nobody uses rests: it is stopped, and the first use starts it
//! again, with its status and endpoint unchanged throughout.
//!
//! Chat launches run through [`ChatRunHost`], the chat host's
//! `ticketry_launch::RunHost`: it joins the Terminal Launch preparation
//! transaction with every T3 id journaled before the first send, sends and
//! settles `launchThread`, and [`ChatLaunchRecovery`] resolves any launch,
//! follow-up or cleanup left without an answer by reading T3 first.
//! [`ChatWatcherRuntime`] owns recovery on every Ready transition and tick,
//! maps each live chat run's T3 snapshot to lifecycle facts, ends a run whose
//! thread the host closed, and marks activity on ended chats. A person reads a
//! run's chat, replies and answers its requests through the same run host.
//!
//! A ticket run launches on the chat host with its own MCP server,
//! `ticketry-r<n>`, registered disabled in T3's settings and switched on for
//! its thread alone, carrying a run grant minted from the injected
//! [`TicketRunAuthority`].
//!
//! Nothing here ever logs or returns a bearer token, a WebSocket ticket or a
//! pairing credential except [`PairingToken::expose_for_url_fragment`], whose
//! caller puts it straight into a navigation. The bearer type is never
//! exported.

mod archive_download;
mod archive_import;
mod archive_unpack;
mod attached_auth_http;
mod attached_disconnect;
mod attached_host;
mod attached_search;
mod attached_server_record;
mod attached_sign_in;
mod auth_session;
mod blocking_work;
mod chat_endpoint;
mod chat_host_executable;
mod chat_name;
mod child_threads;
mod command_journal;
mod conversation_entries;
mod conversation_reading;
mod conversation_snapshot;
mod dev_endpoint;
mod download_partial;
mod environment_router;
mod first_message;
mod first_turn_check;
mod follow_up_delivery;
mod host_access;
mod host_bring_up;
mod host_config;
mod host_health;
mod host_status;
mod install_failure;
mod install_layout;
mod install_record;
mod install_status;
mod installed_runtime_check;
mod launch_fence;
mod launch_options;
mod launch_participant;
mod launch_recovery;
mod launch_send;
mod launch_service;
mod launch_settlement;
mod lifecycle_mapping;
mod linked_peer;
mod linked_peer_admission;
mod linked_peer_readiness;
mod local_provider_readiness;
mod local_worktree_chat;
mod preview_dial;
mod board_thread_handoff;
mod model_selection;
#[cfg(test)]
mod move_conversation;
mod orchestration_commands;
mod outside_activity;
mod owed_chat_work;
mod pairing;
mod pairing_link;
mod person_answer;
mod person_reply;
mod person_request;
mod phone_access;
mod phone_address_check;
mod phone_app_pin;
mod phone_devices;
mod phone_pairing;
mod phone_qr;
mod phone_route;
mod pin;
mod private_file;
mod provider_account;
mod quarantine_attribute;
mod release_pin;
mod remote_chat_view;
mod rest_state;
mod remote_chat_endpoint;
mod request_lifecycle;
mod route_verdict;
mod rpc_connection;
mod rpc_envelope;
mod run_cleanup;
mod run_end;
mod run_grant;
mod run_interrupt;
mod run_server_names;
mod run_servers;
mod run_threads;
mod run_tools_preamble;
mod runtime_installer;
mod runtime_record;
mod secret;
mod server_mode;
mod settings_access;
mod settings_patch;
mod shell_snapshot;
mod sidecar_process;
mod sidecar_rest;
mod sidecar_use;
mod snapshot_request;
mod supervisor;
mod supervisor_hold;
mod switch_pending;
mod t3_connect_status;
mod t3_project;
mod t3_store_activity;
mod t3_watch_store;
mod thread_projection;
mod thread_snapshot;
mod ticket_launch;
mod tree_digest;
mod wake_listener;
mod watcher;
mod ws_ticket;

#[cfg(test)]
mod test_auth_fake;
#[cfg(test)]
mod test_chat_fake;
#[cfg(test)]
mod test_phone_fake;
#[cfg(test)]
mod test_store;
#[cfg(test)]
mod test_support;

pub use archive_unpack::inspect_release_archive;
pub use attached_disconnect::{
    Disconnected, disconnect_attached_environment, disconnect_attached_server,
};
pub use attached_host::{AttachedHost, AttachedHostConfig};
pub use local_worktree_chat::{LocalWorktreeChat, resolve_local_worktree_chat};
pub use attached_server_record::{AttachedConnection, saved_connection, saved_connections};
pub use attached_sign_in::{ConnectRefusal, SignedIn, connect};
pub use blocking_work::{BlockingWork, blocking_work};
pub use chat_endpoint::{ChatEndpoint, SupervisedEndpoint, ThreadLookupError};
pub use chat_host_executable::ChatHostExecutable;
pub use dev_endpoint::{DEV_ENDPOINT_VARIABLE, DevEndpoint, DevEndpointError, PublicChatEndpoint};
pub use environment_router::EnvironmentRouter;
pub use host_config::{
    ChatHostConfig, ChatHostConfigError, T3_DEFAULT_PORT, T3_EXECUTABLE_VARIABLE, T3_PORT_VARIABLE,
};
pub use host_status::{ChatHostStatus, ChatHostStatusReason};
pub use install_record::InstallSource;
pub use install_status::{
    ChatHostInstallStatus, InstallFailureReason, InstallRefusal, RetryReason,
};
pub use installed_runtime_check::{LaunchCheck, verify_installation_at_launch};
pub use launch_options::{LaunchAccountOptions, LaunchEffortOption, LaunchModelOption};
pub use launch_recovery::ChatLaunchRecovery;
#[cfg(feature = "test-checkpoints")]
pub use launch_service::AfterReplyCheckpoint;
pub use launch_service::ChatRunHost;
pub use linked_peer::{LinkedPeer, LinkedPeerError, LinkedPeerSession};
pub use linked_peer_readiness::LinkedPeerReadiness;
pub use preview_dial::LinkedPeerTunnelTickets;
pub use board_thread_handoff::{
    BoardThreadHandoff, BoardThreadHandoffOutcome, BoardThreadLanding, BoardThreadRebind,
    BoardThreadRebindOutcome, BoardThreadTransfer,
};
pub use pairing::{PairingError, PairingToken, mint_pairing_token};
pub use phone_access::{PhoneAccess, PhoneAccessError};
pub use phone_address_check::PhoneAddressCheck;
pub use phone_app_pin::{PHONE_APP_PIN, PhoneAppPin};
pub use phone_devices::PhoneDevice;
pub use phone_pairing::PhonePairing;
pub use phone_route::PhoneRoute;
pub use pin::{T3_PIN, T3Pin};
pub use release_pin::{ReleaseAsset, ReleaseTree, T3ReleasePin, t3_release_pin};
pub use route_verdict::{RouteReport, RouteVerdict, route_verdict};
pub use run_grant::TicketRunAuthority;
pub use run_server_names::RunServerNames;
pub use run_threads::RunThread;
pub use runtime_installer::{ChatHostInstaller, InstallSupervision};
pub use server_mode::{
    ChatDeviceDefault, ServerMode, read_chat_device_default, read_server_mode,
    write_chat_device_default, write_server_mode,
};
pub use sidecar_process::stop_recorded_chat_host;
pub use supervisor::ChatHostSupervisor;
pub use supervisor_hold::SupervisorHold;
pub use switch_pending::SwitchPending;
pub use t3_connect_status::T3ConnectStatus;
pub use thread_snapshot::{ThreadStanding, fetch_thread_standing};
pub use tree_digest::TreeListing;
pub use watcher::ChatWatcherRuntime;

pub use remote_chat_view::{preflight_remote_chat_view, RemoteChatViewPreflight, RemoteChatViewRefusal};

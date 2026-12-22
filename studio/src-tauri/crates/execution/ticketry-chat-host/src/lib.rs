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
//! Chat launches run through [`ChatRunHost`], the chat host's
//! `ticketry_launch::RunHost`: it joins the Terminal Launch preparation
//! transaction with every T3 id journaled before the first send, sends and
//! settles `launchThread`, and [`ChatLaunchRecovery`] resolves any launch,
//! follow-up or cleanup left without an answer by reading T3 first.
//! [`ChatWatcherRuntime`] owns recovery on every Ready transition and tick,
//! maps each live chat run's T3 snapshot to lifecycle facts, ends a run whose
//! thread the host closed, and marks activity on ended chats.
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
mod blocking_work;
mod auth_session;
mod chat_endpoint;
mod chat_reopen;
mod chat_close_turn;
mod chat_host_executable;
mod child_threads;
mod delegation_bind;
mod delegation_commands;
mod delegation_journal;
mod delegation_projection;
mod delegation_service;
mod delegation_verify;
mod command_journal;
mod dev_endpoint;
mod download_partial;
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
mod launch_participant;
mod launch_recovery;
mod launch_send;
mod launch_service;
mod launch_settlement;
mod lifecycle_mapping;
mod model_selection;
mod orchestration_commands;
mod outside_activity;
mod ended_chat_watch;
mod pairing;
mod pairing_link;
mod phone_access;
mod phone_address_check;
mod phone_app_pin;
mod phone_devices;
mod phone_pairing;
mod phone_qr;
mod phone_route;
mod pin;
mod private_file;
mod quarantine_attribute;
mod release_pin;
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
mod switch_pending;
mod settings_access;
mod settings_patch;
mod shell_snapshot;
mod sidecar_process;
mod supervisor;
mod supervisor_hold;
mod t3_connect_status;
mod t3_project;
mod t3_watch_store;
mod thread_projection;
mod thread_retitle;
mod thread_route;
mod thread_snapshot;
mod thread_settle_drain;
mod ticket_launch;
mod tree_digest;
mod watcher;
mod ws_ticket;

#[cfg(test)]
mod test_auth_fake;
#[cfg(test)]
mod test_chat_fake;
#[cfg(test)]
mod test_delegation_fixture;
#[cfg(test)]
mod test_phone_fake;
#[cfg(test)]
mod test_store;
#[cfg(test)]
mod test_support;

pub use archive_unpack::inspect_release_archive;
pub use attached_disconnect::{disconnect_attached_server, Disconnected};
pub use attached_host::{AttachedHost, AttachedHostConfig};
pub use attached_server_record::{saved_connection, AttachedConnection};
pub use attached_sign_in::{connect, ConnectRefusal, SignedIn};
pub use blocking_work::{blocking_work, BlockingWork};
pub use chat_endpoint::{ChatEndpoint, SupervisedEndpoint, ThreadLookupError};
pub use chat_host_executable::ChatHostExecutable;
pub use dev_endpoint::{DevEndpoint, DevEndpointError, PublicChatEndpoint, DEV_ENDPOINT_VARIABLE};
pub use host_config::{
    ChatHostConfig, ChatHostConfigError, T3_DEFAULT_PORT, T3_EXECUTABLE_VARIABLE, T3_PORT_VARIABLE,
};
pub use host_status::{ChatHostStatus, ChatHostStatusReason};
pub use install_record::InstallSource;
pub use install_status::{ChatHostInstallStatus, InstallFailureReason, InstallRefusal, RetryReason};
pub use installed_runtime_check::{verify_installation_at_launch, LaunchCheck};
pub use launch_recovery::ChatLaunchRecovery;
#[cfg(feature = "test-checkpoints")]
pub use launch_service::AfterReplyCheckpoint;
pub use launch_service::ChatRunHost;
pub use pairing::{mint_pairing_token, PairingError, PairingToken};
pub use phone_access::{PhoneAccess, PhoneAccessError};
pub use phone_address_check::PhoneAddressCheck;
pub use phone_app_pin::{PhoneAppPin, PHONE_APP_PIN};
pub use phone_devices::PhoneDevice;
pub use phone_pairing::PhonePairing;
pub use phone_route::PhoneRoute;
pub use pin::{T3Pin, T3_PIN};
pub use release_pin::{t3_release_pin, ReleaseAsset, ReleaseTree, T3ReleasePin};
pub use route_verdict::{route_verdict, RouteReport, RouteVerdict};
pub use run_grant::TicketRunAuthority;
pub use run_server_names::RunServerNames;
pub use run_threads::RunThread;
pub use runtime_installer::{ChatHostInstaller, InstallSupervision};
pub use server_mode::{read_server_mode, write_server_mode, ServerMode};
pub use switch_pending::SwitchPending;
pub use sidecar_process::stop_recorded_chat_host;
pub use supervisor::ChatHostSupervisor;
pub use supervisor_hold::SupervisorHold;
pub use t3_connect_status::T3ConnectStatus;
pub use thread_snapshot::{fetch_thread_standing, ThreadStanding};
pub use tree_digest::TreeListing;
pub use watcher::ChatWatcherRuntime;
